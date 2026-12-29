//! Source text to IR, one function at a time. See docs/DESIGN.md.
//!
//! `scan` finds the items of a file. `lower_fn` takes one through its passes
//! over flat arenas: `parse` (text to tree), `check` (names and types), `flow`
//! (initialisation, moves, borrows and mutability, where there is any) and
//! `lower` (tree to IR, which cannot fail). It looks at other items only
//! through their declarations in `Sigs`, and says which ones it looked at.
use pon_ir::{Block, Diag, Fix, Inst, IrFn, SymId, Term, Ty};

mod builtin;
mod check;
mod consts;
mod flow;
mod item;
mod lex;
mod library;
mod lower;
mod parse;
mod scan;
mod types;

// ---------------------------------------------------------------- Declarations

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
#[repr(u8)]
pub enum Prim { Unit, Bool, I32, U32, I64, U64, Usize, I8, U8, I16, U16, F64, Isize, Char }

/// A type as written, with `Self` replaced by the name it stands for.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum Type {
    Prim(Prim),
    Named(Box<str>),
    Array(Box<(Type, Len)>),
    Slice(Box<Type>),
    Ref(Box<Type>),
    RefMut(Box<Type>),
    Vec(Box<Type>),
    String,
    /// Has no size, so it stands behind a reference.
    Str,
    /// `&'static str`
    StaticStr,
    /// Of one type or more.
    Tuple(Box<[Type]>),
    Option(Box<Type>),
    Result(Box<(Type, Type)>),
    /// One of `types::FAULTS`.
    Fault(u8),
    /// `_`, in the body of a function.
    Open,
}
impl Type {
    /// Is there a `&'static str` in it, outside of what it owns or refers to?
    fn has_static(&self) -> bool {
        match self {
            Type::StaticStr => true,
            Type::Tuple(parts) => parts.iter().any(Type::has_static),
            Type::Option(t) => t.has_static(),
            Type::Result(both) => both.0.has_static() || both.1.has_static(),
            _ => false,
        }
    }
    /// How many parts of it are left open?
    fn open(&self) -> usize {
        match self {
            Type::Open => 1,
            Type::Slice(t) | Type::Ref(t) | Type::RefMut(t) | Type::Vec(t) | Type::Option(t) => t.open(),
            Type::Array(a) => a.0.open(),
            Type::Tuple(parts) => parts.iter().map(Type::open).sum(),
            Type::Result(both) => both.0.open() + both.1.open(),
            _ => 0,
        }
    }
}
impl Default for Type { fn default() -> Self { Type::Prim(Prim::Unit) } }

/// The length of an array type: a number, or the text of a constant expression.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum Len { Value(u64), Text(Box<str>) }

/// What others can see of an item. Equal declarations mean the same as long as
/// the items they mention do.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum Sig { Fn(FnSig), Struct(StructSig), Const(ConstSig) }

/// For a method, `params[0]` is the type of `self`.
#[derive(Clone, PartialEq, Eq, Hash, Debug, Default)]
pub struct FnSig {
    pub params: Vec<Type>, pub ret: Type, pub has_self: bool,
    /// The parameters whose references the result may hold on to, as bits.
    pub from: u8,
    /// As in `item::Header`.
    pub each: Vec<u8>,
}

/// A struct, or an enum if it has variants. The flags are the derived traits, of which `eq` is
/// `PartialEq` and `total` is `Eq`.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct StructSig {
    pub fields: Vec<FieldSig>, pub variants: Option<Vec<VariantSig>>,
    pub clone: bool, pub copy: bool, pub debug: bool, pub eq: bool, pub total: bool,
}
/// The fields of `A(i32, u8)` are named `0` and `1`.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct VariantSig { pub name: Box<str>, pub form: Form, pub fields: Vec<FieldSig>, pub number: Option<ConstValue> }
/// How a variant is written: `A`, `A(i32)` or `A { x: i32 }`.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Form { Plain, Tuple, Named }
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct FieldSig { pub name: Box<str>, pub ty: Type, pub public: bool }

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct ConstSig { pub ty: Type, pub value: ConstValue }
/// The bits of the value where the text shows it, or else the text.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum ConstValue { Bits(u64), Text(Box<str>) }

/// An item found by `scan`: a function, struct, enum or constant. Those in an
/// `impl` block are items of their own, named `Type::name`.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Item {
    pub name: String,
    pub sig: Sig,
    /// Byte range of the item in the file, from its first attribute, `pub` or
    /// keyword to its closing brace or `;`. Two items with equal names, text
    /// and `col` lower to equal IR whenever the declarations they use are equal.
    pub start: u32,
    pub end: u32,
    /// 1-based line of the `fn`, `struct`, `enum` or `const` keyword.
    pub line: u32,
    /// Characters between the start of the line and `start`.
    pub col: u32,
    pub is_test: bool,
}
impl Item {
    pub fn is_fn(&self) -> bool { matches!(self.sig, Sig::Fn(_)) }

    /// A word that means something else in other items once this one is there,
    /// even though they do not depend on it so far: a constant takes the place of
    /// variables of the same name, and a method `clone` that of the derived one.
    /// Whoever adds the item must redo the functions whose text has this word.
    pub fn shadows(&self) -> Option<&str> {
        match &self.sig {
            Sig::Const(_) if owner(&self.name).is_empty() => Some(&self.name),
            Sig::Fn(f) if f.has_self && self.name.ends_with("::clone") => Some("clone"),
            _ => None,
        }
    }
}

/// The type whose `impl` block an item stands in, or "".
fn owner(name: &str) -> &str { name.split_once("::").map_or("", |n| n.0) }

/// Names and declarations of all items. `SymId`s are never reused or changed by
/// later `set` calls, so a daemon can keep one table for its whole life.
pub struct Sigs {
    /// Those of the library come first, without a name here.
    syms: Vec<Sym>,
    /// Every name, one after another.
    text: String,
    /// Open-addressing table of index + 1, or 0 for an empty slot.
    slots: Vec<u32>,
    /// How many constants outside `impl` there are.
    consts: u32,
    /// These are the library's own, whose functions may use memory directly.
    library: bool,
}
struct Sym { start: u32, end: u32, hash: u32, sig: Option<Sig>, is_test: bool, helpers: Helpers }

/// Functions that a struct or enum brings along, in this order.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Helper { Drop, Clone, Eq, Debug }
const HELPERS: [(Helper, &str); 4] = [(Helper::Drop, "drop"), (Helper::Clone, "clone"), (Helper::Eq, "eq"), (Helper::Debug, "debug")];

/// What a symbol has to do with those.
#[derive(Clone, Copy, PartialEq)]
enum Helpers {
    None,
    /// It is a struct, and this is the first of its helpers.
    First(u32),
    /// It is one, of this struct.
    Of(u32),
}

/// `SymId`s below this belong to the library, which is the same for all programs.
pub const LIBRARY: u32 = 256;

impl Default for Sigs { fn default() -> Self { Sigs::new() } }

impl Sigs {
    pub fn new() -> Self {
        let mut s = Sigs::for_library();
        s.library = false;
        let none = || Sym { start: 0, end: 0, hash: 0, sig: None, is_test: false, helpers: Helpers::None };
        s.syms.resize_with(LIBRARY as usize, none);
        s
    }
    /// An empty table in which the numbers start at 0.
    fn for_library() -> Self { Sigs { syms: vec![], text: String::new(), slots: vec![], consts: 0, library: true } }

    /// Id for `name`, allocated on first use.
    pub fn intern(&mut self, name: &str) -> SymId {
        let hash = lex::hash(name.as_bytes());
        if let Some(id) = self.find(name.as_bytes(), hash) { return id }
        if (self.syms.len() + 1) * 2 > self.slots.len() {
            self.slots = vec![0; (self.syms.len() * 4).next_power_of_two().max(64)];
            for i in if self.library { 0 } else { LIBRARY as usize }..self.syms.len() {
                if !matches!(self.syms[i].helpers, Helpers::Of(_)) { self.place(i) }
            }
        }
        let i = self.add(name, hash, Helpers::None);
        self.place(i as usize);
        SymId(i)
    }

    fn add(&mut self, name: &str, hash: u32, helpers: Helpers) -> u32 {
        let start = self.text.len() as u32;
        self.text.push_str(name);
        self.syms.push(Sym { start, end: self.text.len() as u32, hash, sig: None, is_test: false, helpers });
        self.syms.len() as u32 - 1
    }

    /// A function that a declared struct brings along.
    pub(crate) fn helper(&self, of: SymId, which: Helper) -> SymId {
        match self.syms[of.0 as usize].helpers { Helpers::First(i) => SymId(i + which as u32), _ => of }
    }

    /// Declare, change or (with None) remove an item.
    pub fn set(&mut self, sym: SymId, sig: Option<Sig>) {
        let plain = owner(self.name(sym)).is_empty();
        if matches!(sig, Some(Sig::Struct(_))) && self.syms[sym.0 as usize].helpers == Helpers::None {
            self.syms[sym.0 as usize].helpers = Helpers::First(self.syms.len() as u32);
            for (_, what) in HELPERS {
                let name = format!("{}::{{{what}}}", self.name(sym));
                self.add(&name, 0, Helpers::Of(sym.0));
            }
        }
        let s = &mut self.syms[sym.0 as usize];
        if plain {
            self.consts -= matches!(s.sig, Some(Sig::Const(_))) as u32;
            self.consts += matches!(sig, Some(Sig::Const(_))) as u32;
        }
        s.is_test &= sig.is_some();
        s.sig = sig;
    }

    /// Say whether a function is a `#[test]`. rustc leaves tests out of normal
    /// builds, so `lower_fn` reports calls to them from other functions.
    /// `set` with None forgets it.
    pub fn set_test(&mut self, sym: SymId, is_test: bool) { self.syms[sym.0 as usize].is_test = is_test }

    /// Only names that are currently declared.
    pub fn lookup(&self, name: &str) -> Option<(SymId, &Sig)> {
        self.lookup_hashed(name.as_bytes(), lex::hash(name.as_bytes()))
    }

    pub fn name(&self, sym: SymId) -> &str {
        if sym.0 < LIBRARY && !self.library { return library::name(sym) }
        self.name_at(sym.0 as usize)
    }

    fn name_at(&self, i: usize) -> &str { &self.text[self.syms[i].start as usize..self.syms[i].end as usize] }

    fn place(&mut self, i: usize) {
        let mask = self.slots.len() - 1;
        let mut h = self.syms[i].hash as usize & mask;
        while self.slots[h] != 0 { h = (h + 1) & mask }
        self.slots[h] = i as u32 + 1;
    }

    fn find(&self, name: &[u8], hash: u32) -> Option<SymId> {
        if self.slots.is_empty() { return None }
        let mask = self.slots.len() - 1;
        let mut h = hash as usize & mask;
        while self.slots[h] != 0 {
            let i = self.slots[h] as usize - 1;
            if self.syms[i].hash == hash && self.name_at(i).as_bytes() == name { return Some(SymId(i as u32)) }
            h = (h + 1) & mask;
        }
        None
    }

    fn lookup_hashed(&self, name: &[u8], hash: u32) -> Option<(SymId, &Sig)> {
        let id = self.find(name, hash)?;
        Some((id, self.syms[id.0 as usize].sig.as_ref()?))
    }

    fn signature(&self, id: SymId) -> Option<&Sig> { self.syms.get(id.0 as usize)?.sig.as_ref() }

    fn is_test(&self, id: SymId) -> bool { self.syms[id.0 as usize].is_test }

    /// Is it called when the program or a test begins?
    pub(crate) fn starts(&self, id: SymId) -> bool { self.name(id) == "main" || !self.library && self.is_test(id) }

    pub(crate) fn is_library(&self) -> bool { self.library }

    fn any_consts(&self) -> bool { self.consts > 0 }

    /// Names outside `impl` blocks that are declared as `wanted`.
    fn names(&self, wanted: impl Fn(&Sig) -> bool) -> impl Iterator<Item = &[u8]> {
        let all = self.syms.iter().enumerate().filter(move |(_, s)| s.sig.as_ref().is_some_and(&wanted));
        all.map(|(i, _)| self.name_at(i)).filter(|n| owner(n).is_empty()).map(str::as_bytes)
    }

    /// Names of the constants, or of the functions, in the `impl` blocks of a type.
    fn members(&self, of: &str, constants: bool) -> impl Iterator<Item = &[u8]> {
        let all = self.syms.iter().enumerate();
        let all = all.filter(move |(_, s)| s.sig.as_ref().is_some_and(|s| matches!(s, Sig::Const(_)) == constants));
        all.filter_map(move |(i, _)| self.name_at(i).split_once("::").filter(|n| n.0 == of).map(|n| n.1.as_bytes()))
    }
}

/// Find every item quickly, reading declarations but skipping over bodies.
/// Reports duplicate names, anything at top level that is not supported, and
/// unbalanced braces.
pub fn scan(src: &str) -> Result<Vec<Item>, Vec<Diag>> { scan::scan(src) }

pub struct Lowered {
    /// For a struct or constant, a function that does nothing and is of no use.
    pub ir: IrFn,
    /// Distinct functions called. Those that `provide` knows are not items, but
    /// must be part of the program too.
    pub callees: Vec<SymId>,
    /// Distinct types and constants that the result depends on, directly or
    /// through others. If the declaration of one of these or of a callee changes,
    /// the item must be lowered again.
    pub uses: Vec<SymId>,
}

/// A function that no item stands for: one of the library, whose number is below
/// `LIBRARY` and which is always the same, or one that a struct brings along. The
/// others change with the declarations in `uses`. None for all other functions, and
/// for those of a struct that is declared wrongly.
pub fn provide(sym: SymId, sigs: &Sigs) -> Option<Lowered> {
    if sym.0 < LIBRARY { return library::function(sym) }
    let Helpers::Of(of) = sigs.syms.get(sym.0 as usize)?.helpers else { return None };
    let Helpers::First(first) = sigs.syms[of as usize].helpers else { return None };
    lower::helper(sym, SymId(of), HELPERS[(sym.0 - first) as usize].0, sigs)
}
/// Can `provide` make this function?
pub fn is_provided(sym: SymId, sigs: &Sigs) -> bool {
    sym.0 < LIBRARY || matches!(sigs.syms.get(sym.0 as usize), Some(Sym { helpers: Helpers::Of(_), .. }))
}

/// Add what `provide` knows and the functions of a program call, directly or not.
pub fn complete(funcs: &mut Vec<IrFn>, sigs: &Sigs) {
    let mut have: Vec<SymId> = funcs.iter().map(|f| f.sym).collect();
    let mut i = 0;
    while i < funcs.len() {
        for j in 0..funcs[i].insts.len() {
            let Inst::Call { callee, .. } = funcs[i].insts[j] else { continue };
            if !is_provided(callee, sigs) || have.contains(&callee) { continue }
            have.push(callee);
            funcs.extend(provide(callee, sigs).map(|l| l.ir));
        }
        i += 1;
    }
}

/// Check and lower one item. `text` is `&src[item.start..item.end]`. Pure and
/// thread-safe. An empty list of errors means that a declaration this item needs
/// is wrong, which is reported by the item that declares it.
pub fn lower_fn(text: &str, item: &Item, sigs: &Sigs) -> Result<Lowered, Vec<Diag>> {
    let Some(sym) = sigs.find(item.name.as_bytes(), lex::hash(item.name.as_bytes())) else {
        return Err(vec![diag("internal", 0, 0, format!("`{}` was never interned", item.name))]);
    };
    if text.len() > i32::MAX as usize {
        return Err(vec![diag("file-too-large", 0, 0, "functions over 2 GB are not supported".into())]);
    }
    let owner = Some(owner(&item.name)).filter(|o| !o.is_empty());
    let mut p = parse::Parser::new(text, owner);
    let mut attrs = item::Attrs::default();
    p.lx.next();
    while matches!(p.lx.tok, lex::T::Hash | lex::T::OuterDoc) {
        if p.lx.tok == lex::T::OuterDoc {
            p.lx.next();
        } else if !item::attribute(&mut p.lx, &mut p.diags, &mut attrs) {
            return Err(finish(p.diags));
        }
    }
    let mut line = 0;
    let start = item::item_start(&mut p.lx, &mut p.diags, &mut line, owner.is_some());
    let mut tt = types::Types::new(sigs);
    match start {
        Some(item::Start::Fn) if p.diags.is_empty() => function(p, tt, item, sym, line - 1),
        Some(item::Start::Struct | item::Start::Enum) if p.diags.is_empty() => {
            let (mut name, mut at) = Default::default();
            item::struct_decl(&mut p.lx, &mut p.diags, start == Some(item::Start::Enum), attrs.traits, &mut name, &mut at);
            if p.diags.is_empty() && let Err(fault) = tt.declare(sym) {
                p.diags.extend(tt.explain(fault, name, attrs.derive, &at, text.as_bytes()));
            }
            declared(p, tt, sym)
        }
        Some(item::Start::Const) if p.diags.is_empty() => {
            let mut at = item::ConstAt::default();
            let sig = item::const_decl(&mut p.lx, &mut p.diags, owner, &mut at);
            if let Some(sig) = sig && p.diags.is_empty() { p.diags.extend(tt.declare_const(sym, &sig, &at, text)) }
            declared(p, tt, sym)
        }
        _ => Err(finish(p.diags)),
    }
}

/// The result for an item that has no code.
fn declared(p: parse::Parser, tt: types::Types, sym: SymId) -> Result<Lowered, Vec<Diag>> {
    if !p.diags.is_empty() || tt.blocked { return Err(finish(p.diags)) }
    let block = Block { start: 0, end: 0, term: Term::Return(None), loop_depth: 0 };
    let ir = IrFn {
        sym, locals: vec![], param_count: 0, ret: Ty::Unit, insts: vec![], blocks: vec![block], slots: vec![], promises: vec![], strs: vec![],
    };
    Ok(Lowered { ir, callees: vec![], uses: tt.uses })
}

/// A function, of which attributes and `fn` have been read.
fn function(mut p: parse::Parser, mut tt: types::Types, item: &Item, sym: SymId, line: u32) -> Result<Lowered, Vec<Diag>> {
    let mut h = item::Header::default();
    item::header(&mut p.lx, &mut p.diags, &mut h, p.owner);
    if !p.diags.is_empty() { return Err(finish(p.diags)) }
    let mut list = vec![];
    for q in h.params.iter().filter(|q| q.apart) {
        // Go back to where it stands.
        let after = p.lx.clone();
        (p.lx.pos, p.lx.end) = (q.name.0 as usize, q.name.0);
        p.lx.next();
        let pat = p.pattern(false);
        if p.lx.tok != lex::T::Colon && !p.fatal { p.diags.push(item::unexpected(&p.lx, "`:` and a type")); p.fatal = true }
        p.lx = after;
        list.push(p.unpack(pat, [q.name.0, q.name.1, q.hash]));
    }
    let body = p.block(true);
    let body = p.before(&list, body);
    if p.lx.tok != lex::T::Eof && !p.fatal {
        p.diags.push(item::unexpected(&p.lx, "the end of the function"));
        p.fatal = true;
    }
    p.only_conditions(body, false);
    if p.fatal { return Err(finish(p.diags)) }
    let owner = p.owner.unwrap_or("");
    let mut params = Vec::with_capacity(h.params.len());
    for q in &h.params { params.push(tt.in_header(&q.ty, owner, types::At::Sig, q.ty_at, p.lx.src, &mut p.diags)) }
    let ret = tt.in_header(&h.ret, owner, types::At::Sig, h.ret_at, p.lx.src, &mut p.diags);
    if p.diags.is_empty() && lower::by_address(&tt, &params, ret).is_none() {
        let m = "the parameters of this function need more than 8 registers; put some of them together in a struct".into();
        p.diags.push(diag("unsupported", h.name.0, h.name.1, m));
    }
    if let &[_, error] = tt.parts(ret, types::Kind::Result) && tt.sigs.starts(sym) && !tt.is_debug(&types::Vars::default(), error) {
        let m = format!("an error that leaves `{}` is printed, but `{}` does not derive `Debug`", item.name, tt.show(&types::Vars::default(), error));
        p.diags.push(diag("not-printable", h.ret_at.0, h.ret_at.1, m));
    }
    let mut c = check::Checker::new(&mut p, &mut tt, ret, item.is_test);
    c.function(&h, &params, body);
    let mut checked = c.done();
    (checked.from, checked.same, checked.mixed, checked.params) = (h.from, h.same, h.mixed, h.params.len());
    if !h.each.is_empty() { (checked.each, checked.keeps, checked.needs_flow) = (h.each, true, true) }
    if checked.needs_flow && !tt.blocked { flow::check(&mut p, &checked, &tt, body, item.line - line) }
    if !p.diags.is_empty() || tt.blocked { return Err(finish(p.diags)) }
    lower::lower(p, checked, tt, &params, ret, body, sym, (line, item.col)).ok_or_else(Vec::new)
}

/// Reports beyond this many are dropped.
const MAX_DIAGS: usize = 50;

fn finish(mut diags: Vec<Diag>) -> Vec<Diag> {
    diags.sort_by_key(|d| (d.start, d.end));
    diags.truncate(MAX_DIAGS);
    diags
}

fn diag(code: &'static str, start: u32, end: u32, message: String) -> Diag {
    Diag { code, message, start, end, fix: None }
}
fn diag_fix(code: &'static str, start: u32, end: u32, message: String, fix: Option<Fix>) -> Diag {
    Diag { code, message, start, end, fix }
}

/// The one candidate that `name` is probably a misspelling of.
fn suggest<'a>(name: &[u8], candidates: impl Iterator<Item = &'a [u8]>) -> Option<String> {
    let limit = match name.len() { 0..=2 => 0, 3..=5 => 1, _ => 2 };
    let mut best: Option<&[u8]> = None;
    let mut best_d = limit + 1;
    let mut tie = false;
    for c in candidates {
        let d = if c.eq_ignore_ascii_case(name) { 0 } else { distance(name, c, limit) };
        if d < best_d {
            (best, best_d, tie) = (Some(c), d, false);
        } else if d == best_d && best.is_some_and(|b| b != c) {
            tie = true;
        }
    }
    best.filter(|_| !tie).map(|b| String::from_utf8_lossy(b).into_owned())
}

/// Edits (insert, delete, replace, swap neighbours) between two names, or
/// more than `limit` if they are further apart than that.
fn distance(a: &[u8], b: &[u8], limit: usize) -> usize {
    const MAX: usize = 48;
    if a.len().abs_diff(b.len()) > limit || a.len() > MAX || b.len() > MAX { return limit + 1 }
    let mut rows = [[0usize; MAX + 1]; 3];
    for j in 0..=b.len() { rows[0][j] = j }
    for i in 1..=a.len() {
        let (this, prev, prev2) = (i % 3, (i + 2) % 3, (i + 1) % 3);
        rows[this][0] = i;
        for j in 1..=b.len() {
            let mut d = (rows[prev][j] + 1).min(rows[this][j - 1] + 1);
            d = d.min(rows[prev][j - 1] + (a[i - 1] != b[j - 1]) as usize);
            if i > 1 && j > 1 && a[i - 1] == b[j - 2] && a[i - 2] == b[j - 1] { d = d.min(rows[prev2][j - 2] + 1) }
            rows[this][j] = d;
        }
    }
    rows[a.len() % 3][b.len()]
}

#[cfg(test)]
mod tests;
