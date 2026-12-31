//! Source text to IR, one function at a time. See docs/DESIGN.md.
//!
//! `scan` finds the items of a file. `lower_fn` takes one through its passes
//! over flat arenas: `parse` (text to tree), `check` (names and types), `flow`
//! (initialisation, moves, borrows and mutability, where there is any) and
//! `lower` (tree to IR, which cannot fail). It looks at other items only
//! through their declarations in `Sigs`, and says which ones it looked at.
use pon_ir::{Block, Diag, Fix, Inst, IrFn, SymId, Term, Ty};
use std::sync::Arc;

mod block;
mod builtin;
mod certain;
mod cfg;
mod check;
mod columns;
mod consts;
pub mod files;
mod flow;
mod families;
mod defaults;
mod formed;
mod instance;
mod item;
mod lex;
pub mod macros;
mod library;
mod layout;
mod list;
mod lower;
mod marks;
mod modules;
mod names;
mod object;
mod parse;
mod run;
mod fixed;
pub mod pre;
mod rust_names;
mod scan;
mod sizes;
mod traits;
mod type_text;
mod types;
mod written;
pub use instance::set_target;
pub use library::{in_release, stays_alone};
pub use parse::{clearer, stripped, stripped_made};
use instance::is_std;
pub use modules::{path as item_path, short as item_short};
use list::List;
use modules::Modules;
pub use written::{Around, Bound, Generics, Len, Lt, Of, TraitRef, Type};

// ---------------------------------------------------------------- Declarations

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
#[repr(u8)]
/// `Never` is only the result of a function.
pub enum Prim { Unit, Bool, I32, U32, I64, U64, Usize, I8, U8, I16, U16, F64, Isize, Char, F32, I128, U128, Never }

/// What others can see of an item. Equal declarations mean the same as long as
/// the items they mention do.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum Sig {
    Fn(FnSig), Struct(StructSig), Const(ConstSig), Trait(TraitSig), Impl(ImplSig), Alias(AliasSig),
    /// What `use` brings in, with its whole path.
    Use(Box<str>),
    /// All names of a file with modules. Everything in it depends on this.
    Modules(Arc<Modules>),
}

/// For a method, `params[0]` is the type of `self`.
#[derive(Clone, PartialEq, Eq, Hash, Debug, Default)]
pub struct FnSig {
    pub params: Vec<Type>, pub ret: Type, pub has_self: bool,
    /// It is an `unsafe fn`.
    pub danger: bool,
    /// That `self` is none of `Self`, `&Self` and `&mut Self`, but as `Rc<Self>` or `&Rc<Self>`.
    pub typed: bool,
    pub generics: Option<Arc<Generics>>,
    /// Who uses a function with type parameters makes a copy of it, and needs its text.
    pub body: Option<Arc<Body>>,
    /// It is a `const fn`, or no function but a constant of a trait or `impl`. Who needs its value while compiling
    /// needs its text.
    pub fixed: Option<Arc<Fixed>>,
    /// `#[track_caller]`: what fails in it is reported where it is called.
    pub tracked: bool,
}
impl FnSig {
    /// Is it a constant of a trait or `impl`?
    pub fn is_constant(&self) -> bool { self.fixed.as_ref().is_some_and(|f| f.constant) }
    /// Is there an `impl Trait` in its result?
    pub fn hides(&self) -> bool { self.generics.as_ref().is_some_and(|g| !g.opaque.is_empty()) }
    /// Has it only simple types, and no parameters for lifetimes or types? Then nothing in it can be kept or demanded.
    pub fn is_plain(&self) -> bool { self.generics.is_none() && self.params.iter().chain([&self.ret]).all(|t| matches!(t, Type::Prim(_))) }
}
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Fixed { pub text: Box<str>, pub constant: bool }
/// The text of an item, and the characters before it on its line.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Body { pub text: Box<str>, pub col: u32 }

/// A struct, or an enum if it has variants.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct StructSig {
    pub fields: Vec<FieldSig>, pub variants: Option<Vec<VariantSig>>,
    /// How a struct is written: `struct A;`, `struct A(i32);` or `struct A { x: i32 }`.
    pub form: Form,
    /// The traits it derives, one bit for each `Known`.
    pub derives: u16,
    /// Of which type the numbers of the variants are.
    pub numbers: Prim,
    /// What `#[repr(..)]` before it says, with which rustc may give it another size: bits of `item`, or 0.
    pub repr: u8,
    pub generics: Option<Arc<Generics>>,
    /// Relative `(lines_above, col)` of `Clone` inside `#[derive(Clone)]`, or `(0, 0)`.
    pub clone_at: (u32, u32),
}

/// In `StructSig::derives`: there is a `#[derive()]`, but nothing in it. That still makes a difference for names.
pub const NOTHING_DERIVED: u16 = 1 << 15;
/// In `StructSig::derives`: `Clone` is derived where `Copy` is known to be, and there is no type parameter. Then `clone`
/// copies the value as it is, without asking what is in it.
pub const CLONE_COPIES: u16 = 1 << 14;
/// Traits that the compiler itself knows, in the order of their bits.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Known { Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Default, Display,
    /// What runs when a value goes away. In the library, such types have the address of what they own as their first
    /// field, and own nothing if that is 0. For those of a program, which are laid as in Rust, there is a flag beside the variable: `lower/flag.rs`.
    Drop,
}
impl Known {
    pub const ALL: [Known; Known::NAMES.len()] = [Known::Clone, Known::Copy, Known::Debug, Known::PartialEq, Known::Eq, Known::PartialOrd, Known::Ord, Known::Hash, Known::Default, Known::Display, Known::Drop];
    pub const NAMES: [&str; 11] = ["Clone", "Copy", "Debug", "PartialEq", "Eq", "PartialOrd", "Ord", "Hash", "Default", "Display", "Drop"];
    pub fn bit(self) -> u16 { 1 << self as u8 }
}

/// `Self` is the first of the type parameters in `around`, which has the bounds too.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct TraitSig {
    pub around: Arc<Around>,
    /// Whatever has this trait must have these too.
    pub supers: Vec<TraitRef>,
    pub assoc: Vec<AssocSig>,
    pub methods: Vec<MethodSig>,
    /// Its types with lifetimes of their own, and how many those are. Each is a trait of its own: see `families`.
    pub families: written::Few<(Box<str>, u8)>,
}
/// `type Name: Bounds;` in a trait.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct AssocSig { pub name: Box<str>, pub bounds: Vec<TraitRef>, /** It may have no size. */ pub loose: bool, /** It lasts as long as these. */ pub lives: Vec<Lt>, /** If it has lifetimes of its own, until `families::split`. */ pub own: Option<Box<families::Family>> }
/// A function in a trait. `default`: it has a body, and is an item of its own too.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct MethodSig { pub name: Box<str>, pub sig: FnSig, pub default: bool }
/// `impl Trait for Type`, whose functions are items of their own.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct ImplSig { pub around: Arc<Around>, pub of: TraitRef, pub danger: bool, pub assoc: Vec<(Box<str>, Type)>, pub methods: Vec<Box<str>>, /** Its types with lifetimes of their own, until `families::split`. */ pub families: written::Few<families::Member>, /** What those are, after that. */ pub types: written::Few<(Box<str>, Type)> }
/// `type Name<T> = ..;`
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct AliasSig { pub generics: Option<Arc<Generics>>, pub ty: Type }
/// The fields of `A(i32, u8)` are named `0` and `1`.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct VariantSig { pub name: Box<str>, pub form: Form, pub fields: Vec<FieldSig>, pub number: Option<ConstValue>,
    /// It has the attribute `#[default]`.
    pub usual: bool,
}
/// How a variant is written: `A`, `A(i32)` or `A { x: i32 }`.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Form { Plain, Tuple, Named }
/// `open`: how many modules further out it is seen than its struct stands, or `OPEN`.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct FieldSig { pub name: Box<str>, pub ty: Type, pub open: u8, pub plain_prim: bool }
/// Of a field that can be seen everywhere, and of one that its whole crate sees: no module is as deep as that.
pub const OPEN: u8 = u8::MAX;
pub const IN_CRATE: u8 = OPEN - 1;

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct ConstSig {
    pub ty: Type, pub value: ConstValue,
    /// It is a `static`, which is one place that all use, not a value of its own for each.
    pub place: bool,
    /// If there may be a closure in it: how many lines below the item the text begins, and in which column.
    pub at: (u32, u32),
}
/// The bits of the value where the text shows it, or else the text.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum ConstValue { Bits(u64), Text(Box<str>) }

/// An item found by `scan`. Those in an `impl` block or trait are items of their own, named
/// `Type::name`, `Trait::name` or `<Type as Trait>::name`; the block of `impl Trait for Type` is one
/// too, named `<Type as Trait>`.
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
    pub expects: Expects,
    /// Is it there only for tests, because of `#[test]` or `#[cfg(test)]` before it or something around it?
    pub testing: bool,
    /// Only while the file is read: the byte ranges of the functions that it was declared in. The table of names says
    /// where it is known.
    #[doc(hidden)]
    pub within: Option<Box<Vec<(u32, u32)>>>,
    /// What may stay though it is an error in Rust, because of `#[allow(..)]` before it or something around it:
    /// `certain::TOO_LARGE` and those after it. The upper half has what `forbid` says.
    pub allows: u16,
}
/// What `#[ignore]` and `#[should_panic]` say about a test.
#[derive(Clone, PartialEq, Eq, Default, Debug)]
pub struct Expects {
    pub ignored: bool,
    /// It passes only with a panic whose message has this in it.
    pub panic: Option<Box<str>>,
}
impl Item {
    fn known_at(&self, start: u32, end: u32) -> bool { self.within.as_ref().is_none_or(|w| w.iter().any(|w| w.0 <= start && end <= w.1)) }

    /// An error if this item is there only for tests, and `user`, which has the text `text` and
    /// depends on it, is not: rustc leaves it out where it builds a program. Whoever lowers
    /// all items must ask this for each of the `callees` and `uses`.
    pub fn tests_only(&self, user: &Item, text: &str) -> Option<Diag> {
        if !self.testing || user.testing { return None }
        let full = self.name.rsplit_once("::").map_or(&*self.name, |(of, name)| if self.name.starts_with('<') { of } else { name });
        let name = if self.name.starts_with('<') { full } else { modules::short(full) };
        let whole = |i: usize| ![text[..i].chars().next_back(), text[i + name.len()..].chars().next()].into_iter().flatten().any(|c| c == '_' || c.is_alphanumeric());
        let (start, end) = text.match_indices(name).find(|m| whole(m.0)).map_or((0, 1), |m| (m.0, m.0 + name.len()));
        let what = if name.starts_with('<') { format!("`impl {} for {}`", full.rsplit_once(" as ").map_or("", |(_, t)| t.trim_end_matches('>')), full.rsplit_once(" as ").map_or("", |(t, _)| t.trim_start_matches('<'))) } else { format!("`{name}`") };
        let m = modules::shown(&format!("{what} is there only for tests, because of `#[{}]`, so only tests can use it", if self.is_test { "test" } else { "cfg(test)" })).into_owned();
        Some(diag("only-for-tests", user.start + start as u32, user.start + end as u32, m))
    }

    /// Is it a function that is compiled for itself, not a copy for each set of types?
    pub fn is_fn(&self) -> bool { matches!(&self.sig, Sig::Fn(f) if f.body.is_none() && !f.is_constant()) }

    /// Does its result have an `impl Trait`? Then what it is made of matters to its users, and not just its declaration.
    pub fn hides(&self) -> bool { matches!(&self.sig, Sig::Fn(FnSig { generics: Some(g), .. }) if !g.opaque.is_empty()) }

    /// Identifier words in another item's text whose meaning can change when this item is added,
    /// removed, or has its signature changed.
    pub fn own_words<'a>(&'a self, out: &mut Vec<&'a str>) {
        let mut push = |w: &'a str| if !w.is_empty() { out.push(w) };
        match &self.sig {
            Sig::Impl(im) => {
                push(families::of(modules::short(im.of.name.rsplit_once("::").map_or(&*im.of.name, |(_, n)| n))));
                for m in &im.methods { push(m); }
                for (a, _) in &im.assoc { push(a); }
            }
            _ if !owner(&self.name).is_empty() => {
                if let Some((_, m)) = self.name.rsplit_once("::") { push(if modules::is_twin(m) { m.split(modules::IN).next().unwrap_or(m) } else { m }); }
            }
            Sig::Trait(t) => {
                push(families::of(modules::short(&self.name)));
                for m in &t.methods { push(&m.name); }
                for a in &t.assoc { push(&a.name); }
            }
            _ if !self.name.starts_with('<') => push(modules::short(&self.name)),
            _ => {}
        }
    }
}

/// The block around a function.
fn block_of(s: &Sig) -> Option<&written::Around> { match s { Sig::Fn(f) => f.generics.as_ref()?.around.as_deref(), _ => None } }

/// Is it known that who has a value of this type knows one of those in `out`?
fn collect_user_types(sigs: &Sigs, ty: &Type, depth: u8, out: &mut Vec<SymId>) -> bool {
    let (mut any_user, mut lost) = (false, false);
    ty.walk(&mut |t| {
        let name = match t {
            Type::Named(n) => Some(&**n),
            Type::Of(o) => Some(&*o.name),
            Type::Dyn(of) => Some(&*of.0.name),
            _ => None,
        };
        let Some(n) = name else { return };
        if let Some((s, sig)) = sigs.look(n, false) {
            if !is_std(s) {
                match sig {
                    Sig::Alias(a) if depth < 8 => {
                        out.push(s);
                        any_user |= collect_user_types(sigs, &a.ty, depth + 1, out);
                    }
                    Sig::Struct(_) | Sig::Trait(_) => {
                        out.push(s);
                        any_user = true;
                    }
                    Sig::Alias(_) => lost = true,
                    _ => {}
                }
            }
        } else if let Some(s) = sigs.find(n.as_bytes(), lex::hash(n.as_bytes())) && s.0 >= LIBRARY {
            out.push(s);
            any_user = true;
        }
    });
    any_user && !lost
}

/// The type whose `impl` block an item stands in, the trait, or `<Type as Trait>`. Or else "".
fn owner(name: &str) -> &str { if name.ends_with('>') { "" } else { name.rfind("::").map_or("", |i| &name[..i]) } }

/// Names and declarations of all items. `SymId`s are never reused or changed by
/// later `set` calls, so a daemon can keep one table for its whole life.
pub struct Sigs {
    /// The text of the file is what macros made, see `marks`.
    pub marked: bool,
    /// It says `unsafe`, so it can see how large and where the parts of a value are.
    pub raw: bool,
    /// Those of the library come first, without a name here.
    syms: Vec<Sym>,
    /// A bit for each of them, see `Sig::is_quiet`. Apart, because a long list of them may be asked for this.
    quiet: Vec<u64>,
    /// Every name, one after another.
    text: String,
    /// Open-addressing table of index + 1, or 0 for an empty slot.
    slots: Vec<u32>,
    /// How many constants outside `impl` there are.
    consts: u32,
    /// How many types and traits have defaults for their parameters.
    defaults: u32,
    /// How many functions have a `self` like `Rc<Self>`.
    typed: u32,
    /// How many have a name like `S::f‹1`. See `twins`.
    twins: u32,
    /// Structs whose name is also a value, as that of `struct A;` or `struct A(i32);`.
    values: u32,
    /// How many of the items are traits or `impl Trait for Type`.
    impls: u32,
    /// And how many are types with a `#[repr(align(..))]`.
    placed: u32,
    /// What was found out about the lifetimes of declared types: many functions ask for the same.
    facts: std::sync::Mutex<flow::AllFacts>,
    /// And what they lead to, see `leads_to`.
    leads: std::sync::Mutex<std::collections::HashMap<(SymId, bool), u32>>,
    /// How many of them `use` brings in.
    imports: Vec<SymId>,
    /// These are the library's own, whose functions may use memory directly.
    library: bool,
    check_only: bool,
    /// How rustc calls the program, which it has from the name of the file.
    program: String,
    made: std::sync::Mutex<instance::Table>,
    modules: Option<SymId>,
    known_impls: std::sync::OnceLock<instance::Impls>,
    /// The same without what is there only for tests, if there is any of that.
    known_impls_without: std::sync::OnceLock<instance::Impls>,
    /// How many traits and `impl` blocks are there only for tests.
    for_tests: u32,
    /// See `see_tests`.
    all_tests: bool,
}
struct Sym { start: u32, end: u32, hash: u32, order: u32, sig: Option<Sig>, is_test: bool, /** Is it known only to tests? */ testing: bool, allows: u16, helpers: Helpers }

/// Functions that a struct or enum brings along, in this order. Those that few need are made like
/// copies.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Helper { Drop, Clone, Eq, Debug, Order, Total,
    /// `{:?}` for a `Formatter` that can say more, or for parts that do it in their own way.
    Shown,
    /// What the table of a `dyn Fn(..)` has, and that of a `dyn FnOnce(..)`.
    Call, CallOnce,
}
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
        let none = || Sym { start: 0, end: 0, hash: 0, order: 0, sig: None, is_test: false, testing: false, allows: 0, helpers: Helpers::None };
        s.syms.resize_with(LIBRARY as usize, none);
        s
    }
    /// An empty table in which the numbers start at 0.
    fn for_library() -> Self { Sigs { marked: false, raw: false, syms: vec![], quiet: vec![], text: String::new(), slots: vec![], consts: 0, defaults: 0, typed: 0, twins: 0, values: 0, impls: 0, placed: 0, facts: Default::default(), leads: Default::default(), imports: vec![], library: true, check_only: false, program: String::new(), modules: None, made: Default::default(), known_impls: Default::default(), known_impls_without: Default::default(), for_tests: 0, all_tests: false } }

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
        let order = self.syms.len() as u32;
        self.syms.push(Sym { start, end: self.text.len() as u32, hash, order, sig: None, is_test: false, testing: false, allows: 0, helpers });
        order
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
        self.forget_impls();
        self.forget_plans();
        let s = &mut self.syms[sym.0 as usize];
        self.impls -= matches!(s.sig, Some(Sig::Impl(_) | Sig::Trait(_))) as u32;
        self.impls += matches!(sig, Some(Sig::Impl(_) | Sig::Trait(_))) as u32;
        let placed = |s: &Option<Sig>| matches!(s, Some(Sig::Struct(s)) if s.repr & item::ALIGN != 0) as u32;
        self.placed = self.placed - placed(&s.sig) + placed(&sig);
        // Keep import lookup in symbol order when the daemon replaces an item.
        let import = matches!(sig, Some(Sig::Use(_)));
        if import != matches!(s.sig, Some(Sig::Use(_))) {
            let i = self.imports.partition_point(|id| id.0 < sym.0);
            if import { self.imports.insert(i, sym) } else { self.imports.remove(i); }
        }
        if matches!(sig, Some(Sig::Modules(_))) { self.modules = Some(sym) } else if self.modules == Some(sym) { self.modules = None }
        let is_typed = |s: &Option<Sig>| matches!(s, Some(Sig::Fn(f)) if f.typed);
        self.typed = self.typed + is_typed(&sig) as u32 - is_typed(&s.sig) as u32;
        if !plain && modules::is_twin(&self.text[s.start as usize..s.end as usize]) { self.twins = self.twins + sig.is_some() as u32 - s.sig.is_some() as u32 }
        // Nearly all are functions, and those are none of these.
        let other = |s: &Option<Sig>| !matches!(s, None | Some(Sig::Fn(_)));
        if plain && (other(&sig) || other(&s.sig)) {
            self.consts -= matches!(s.sig, Some(Sig::Const(_))) as u32;
            self.defaults -= s.sig.as_ref().is_some_and(Sig::has_defaults) as u32;
            self.defaults += sig.as_ref().is_some_and(Sig::has_defaults) as u32;
            self.consts += matches!(sig, Some(Sig::Const(_))) as u32;
            let is_value = |s: &Option<Sig>| matches!(s, Some(Sig::Struct(s)) if s.variants.is_none() && s.form != Form::Named);
            self.values -= is_value(&s.sig) as u32;
            self.values += is_value(&sig) as u32;
        }
        self.for_tests -= (s.testing && matches!(s.sig, Some(Sig::Impl(_) | Sig::Trait(_)))) as u32;
        self.for_tests += (s.testing && matches!(sig, Some(Sig::Impl(_) | Sig::Trait(_)))) as u32;
        if sig.is_none() { (s.is_test, s.testing) = (false, false) }
        let (at, bit) = (sym.0 as usize / 64, 1 << (sym.0 % 64));
        if at >= self.quiet.len() { self.quiet.resize(at + 1, 0) }
        if sig.as_ref().is_some_and(Sig::is_quiet) { self.quiet[at] |= bit } else { self.quiet[at] &= !bit }
        s.sig = sig;
    }
    /// May a function that names this be looked at without its loans? See `Sig::is_quiet`.
    pub(crate) fn is_quiet(&self, sym: SymId) -> bool { if is_std(sym) { self.signature(sym).is_none_or(Sig::is_quiet) } else { sym.0 < LIBRARY || self.quiet.get(sym.0 as usize / 64).is_some_and(|q| q >> (sym.0 % 64) & 1 != 0) } }

    fn all_facts(&self) -> std::sync::MutexGuard<'_, flow::AllFacts> { self.facts.lock().unwrap_or_else(|e| e.into_inner()) }
    fn all_leads(&self) -> std::sync::MutexGuard<'_, std::collections::HashMap<(SymId, bool), u32>> { self.leads.lock().unwrap_or_else(|e| e.into_inner()) }
    fn forget_impls(&mut self) {
        self.facts.get_mut().unwrap_or_else(|e| e.into_inner()).clear();
        self.leads.get_mut().unwrap_or_else(|e| e.into_inner()).clear();
        self.known_impls.take();
        self.known_impls_without.take();
    }

    /// Record the item's source order in the current file so trait/impl ordering and
    /// diagnostics do not depend on daemon history.
    pub fn set_order(&mut self, sym: SymId, order: u32) {
        if let Some(s) = self.syms.get_mut(sym.0 as usize) && s.order != order {
            s.order = order;
            self.forget_impls();
        }
    }
    pub(crate) fn order(&self, sym: SymId) -> u32 {
        self.syms.get(sym.0 as usize).map_or(sym.0, |s| s.order)
    }

    /// Say what else is known of an item, after `set`, which forgets it if there is None.
    pub fn set_marks(&mut self, sym: SymId, item: &Item) {
        let s = &mut self.syms[sym.0 as usize];
        let moved = s.testing != item.testing && matches!(s.sig, Some(Sig::Impl(_) | Sig::Trait(_)));
        (s.is_test, s.testing, s.allows) = (item.is_test, item.testing, item.allows);
        if !moved { return }
        if item.testing { self.for_tests += 1 } else { self.for_tests -= 1 }
        self.known_impls_without.take();
        self.leads.get_mut().unwrap_or_else(|e| e.into_inner()).clear();
        self.forget_plans();
    }
    /// Does what a function without `#[cfg(test)]` can use depend on whether it is a test?
    pub(crate) fn sees_tests(&self, sym: SymId) -> bool { self.for_tests == 0 || self.all_tests || is_std(sym) || self.syms.get(sym.0 as usize).is_none_or(|s| s.testing) }
    /// Is it there only for tests? See `Item::tests_only`.
    pub(crate) fn is_testing(&self, sym: SymId) -> bool { !is_std(sym) && self.syms.get(sym.0 as usize).is_some_and(|s| s.testing) }
    /// See `Item::allows`.
    pub(crate) fn allows(&self, sym: SymId) -> u16 { self.syms.get(sym.0 as usize).map_or(0, |s| s.allows) }

    /// Only names that are currently declared.
    pub fn lookup(&self, name: &str) -> Option<(SymId, &Sig)> {
        self.lookup_hashed(name.as_bytes(), lex::hash(name.as_bytes()))
    }

    pub fn name(&self, sym: SymId) -> &str {
        if sym.0 < LIBRARY && !self.library { return library::name(sym) }
        if is_std(sym) { return instance::std_name(sym) }
        if let Some(from) = self.made_from(sym) { return if let instance::Made::Copy { of, .. } = &*from { self.name(*of) } else { "closure" } }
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

    /// The functions of this name for other type arguments, without the first one. See `Scanner::numbered`.
    pub(crate) fn twins(&self, name: &str) -> Vec<(SymId, &written::Around)> {
        // The library has none.
        if self.twins == 0 { return vec![] }
        (1..modules::MAX_TWINS).map_while(|n| self.lookup(&format!("{name}{}{n}", modules::IN))).filter_map(|(s, sig)| Some((s, block_of(sig)?))).collect()
    }
    fn own(&self, id: SymId) -> Option<&Sig> { self.syms.get(id.0 as usize)?.sig.as_ref() }
    pub(crate) fn sym_count(&self) -> usize { self.syms.len() }
    pub(crate) fn sym_meta(&self, i: usize) -> (u32, u32, u32) { let s = &self.syms[i]; (s.start, s.end, s.hash) }
    pub(crate) fn own_at(&self, i: usize) -> Option<&Sig> { self.syms[i].sig.as_ref() }
    pub(crate) fn all_text(&self) -> &str { &self.text }
    pub(crate) fn all_slots(&self) -> &[u32] { &self.slots }

    pub(crate) fn is_test(&self, id: SymId) -> bool { self.syms.get(id.0 as usize).is_some_and(|s| s.is_test) }

    /// Is it called when the program or a test begins?
    pub(crate) fn starts(&self, id: SymId) -> bool { !instance::is_made(id) && !is_std(id) && self.name(id) == "main" || !self.library && self.is_test(id) }

    /// For a one-shot check whose lowered functions will never be emitted.
    /// A daemon keeps its functions for later builds and needs their positions.
    pub fn omit_call_sites(&mut self) { self.check_only = true }
    pub fn name_program(&mut self, file: &str) { self.program = std::path::Path::new(file).file_stem().map_or("main".into(), |n| n.to_string_lossy().replace('-', "_")) }
    pub(crate) fn program(&self) -> &str { &self.program }
    /// Check ordinary functions as `rustc --test` does too: with the traits and `impl` blocks that are there only for tests.
    pub fn see_tests(&mut self) { self.all_tests = true }
    /// Are there any of those?
    pub fn has_some_for_tests(&self) -> bool { self.for_tests > 0 }
    pub(crate) fn is_library(&self) -> bool { self.library }

    fn any_consts(&self) -> bool { self.consts > 0 }
    fn any_values(&self) -> bool { self.values > 0 }
    /// Does a `#[repr(align(..))]` of the program ask for a place that a value may not get here?
    pub(crate) fn asks_for_place(&self) -> bool { self.placed > 0 }
    /// Is there a trait or an `impl Trait for Type`?
    fn has_impls(&self) -> bool { self.impls > 0 }

    fn has_uses(&self) -> bool { !self.imports.is_empty() || self.modules.is_some() }
    fn modules(&self) -> Option<&Modules> { match self.own(self.modules?) { Some(Sig::Modules(m)) => Some(m), _ => None } }
    /// The modules, and the one or the block in which the item with this name stands.
    fn at(&self, name: &str) -> Option<(&Modules, u16)> { self.modules().map(|m| (m, m.stands(name))) }

    /// Names outside `impl` blocks that are declared as `wanted`.
    fn names(&self, wanted: impl Fn(&Sig) -> bool) -> impl Iterator<Item = &[u8]> {
        let all = self.syms.iter().enumerate().filter(move |(_, s)| s.sig.as_ref().is_some_and(&wanted));
        all.map(|(i, _)| self.name_at(i)).filter(|n| owner(n).is_empty()).map(str::as_bytes)
    }

    /// Names of the constants, or of the functions, in the `impl` blocks of a type.
    fn members(&self, of: &str, constants: bool) -> impl Iterator<Item = &[u8]> {
        let all = self.syms.iter().enumerate();
        let all = all.filter(move |(_, s)| s.sig.as_ref().is_some_and(|s| matches!(s, Sig::Const(_)) == constants));
        all.filter_map(move |(i, _)| self.name_at(i).split_once("::").filter(|n| n.0 == of && !n.1.contains(modules::IN)).map(|n| n.1.as_bytes()))
    }
    /// The struct or enum that `item` is a function of. Its name says something only to those who know that type.
    ///
    /// Why nobody is missed who does not write the type: checking depends on nothing but the text and what this table
    /// answers. Up to the first question that is answered otherwise now, it goes as the last time. Without an error that
    /// question can only be for `Type::name`, and is put for a receiver, or what it leads to, of this type, or for a path.
    /// All types come from `Types::entry`, written or not, which notes them in `uses`, and nothing is ever taken out of
    /// that, not even what was only tried. So the last time has the type in its `uses`. A path has it too, or its name is
    /// in the text. Only a `use` could give the function itself another path. What had an error is always checked again,
    /// and copies are made again when their template is.
    fn owner_of(&self, item: &Item) -> Option<(SymId, &str)> {
        let Sig::Fn(_) = item.sig else { return None };
        let (of, name) = item.name.rsplit_once("::")?;
        let (sym, Sig::Struct(_)) = self.lookup(of)? else { return None };
        let short = modules::short(self.name(sym));
        // In a module it may have another name.
        if self.modules().is_some_and(|m| m.names_of(self.name(sym)).any(|n| n != short)) { return None }
        (!self.uses().any(|u| u.1.rsplit("::").next() == Some(name))).then_some((sym, short))
    }
    /// What other items can change meaning when `item` is added, removed, or changes signature.
    /// Appends identifier words to match against item text, each with the type that must be known there for it to
    /// matter, and `SymId`s to treat as changed; returns `true` when every item and provided function must be
    /// checked again (blanket or non-user-type `impl`).
    ///
    /// The table of modules is not for this: see `Modules::renamed`.
    pub fn affects<'a>(&'a self, item: &'a Item, words: &mut Vec<Word<'a>>, syms: &mut Vec<SymId>) -> bool {
        let mut plain = vec![];
        item.own_words(&mut plain);
        // `write!(to, ..)` is a call of `to.write_fmt(..)`.
        if plain.contains(&"write_fmt") { plain.extend(["write", "writeln"]) }
        let owner = self.owner_of(item);
        let all = self.affects_beyond(item, &mut plain, syms);
        words.extend(plain.into_iter().map(|w| (w, owner)));
        all
    }
    /// A formatter may have to deliver its output in separate pieces, even
    /// inside helpers that do not name the writer. Test-only impls are
    /// visible to library copies and tests, but not to ordinary functions.
    pub fn writer_modes(&self) -> [bool; 2] {
        let all = self.sees_pieces(true);
        [all, all && (self.for_tests == 0 || self.sees_pieces(false))]
    }

    fn affects_beyond<'a>(&'a self, item: &'a Item, words: &mut Vec<&'a str>, syms: &mut Vec<SymId>) -> bool {
        match &item.sig {
            Sig::Use(path) => {
                if let Some((_, Sig::Trait(t))) = self.look(path, false) { t.words(words) }
                false
            }
            Sig::Impl(im) => self.affected_by(im, words, syms),
            _ => false,
        }
    }
    /// The functions of a trait that a name of a module means, if it does: they can be called where it is brought in.
    pub fn brought<'a>(&'a self, is: &str, words: &mut Vec<&'a str>) {
        let found = if is.starts_with("std::") { names::find(is).and_then(instance::std_item) } else { self.lookup(is) };
        let Some((_, Sig::Trait(t))) = found else { return };
        let from = words.len();
        t.words(words);
        if words[from..].contains(&"write_fmt") { words.extend(["write", "writeln"]) }
    }
    fn affected_by<'a>(&'a self, im: &'a ImplSig, words: &mut Vec<&'a str>, syms: &mut Vec<SymId>) -> bool {
        if let Some((of, sig)) = self.look(&im.of.name, false) {
            if !is_std(of) { syms.push(of); }
            if let Sig::Trait(t) = sig { t.words(words) }
        }
        !collect_user_types(self, &im.around.this, 0, syms)
    }
}
/// A method appearing for the first time or disappearing altogether can
/// change lookup in a library copy, even without an implementation.
/// Ordinary items are already matched by their identifier words.
pub fn library_methods_changed(old: &[Item], new: &[Item]) -> bool {
    fn names(items: &[Item]) -> std::collections::HashSet<(&str, bool)> {
        let mut names = std::collections::HashSet::new();
        for item in items {
            if let Sig::Trait(t) = &item.sig {
                for m in &t.methods {
                    names.insert((&*m.name, true));
                    if !item.testing { names.insert((&*m.name, false)); }
                }
            }
        }
        names
    }
    names(old).symmetric_difference(&names(new)).any(|(name, _)| instance::library_calls(name))
}

/// A name, and the type that it is one of, if it is.
pub type Word<'a> = (&'a str, Option<(SymId, &'a str)>);
/// What a name can have in it.
const WORD: [bool; 256] = { let (mut t, mut i) = ([false; 256], 0); while i < 256 { let c = i as u8; t[i] = c.is_ascii_alphanumeric() || c == b'_' || c >= 0x80; i += 1 } t };
/// Hashes names quickly. Whoever writes a program to make it slow has a slow program.
#[derive(Clone, Copy, Default)]
pub struct Quick(u64);
impl std::hash::Hasher for Quick {
    fn write(&mut self, bytes: &[u8]) {
        for part in bytes.chunks(8) { let mut n = [0; 8]; n[..part.len()].copy_from_slice(part); self.write_u64(u64::from_le_bytes(n)) }
    }
    fn write_u8(&mut self, n: u8) { self.write_u64(n as u64) }
    fn write_u16(&mut self, n: u16) { self.write_u64(n as u64) }
    fn write_u64(&mut self, n: u64) { self.0 = (self.0.rotate_left(5) ^ n).wrapping_mul(0x9E37_79B9_7F4A_7C15) }
    fn write_usize(&mut self, n: usize) { self.write_u64(n as u64) }
    // The upper bits are the good ones, and a table takes the lower.
    fn finish(&self) -> u64 { self.0.rotate_left(26) }
}
pub type Map<K, V> = std::collections::HashMap<K, V, std::hash::BuildHasherDefault<Quick>>;
pub type Set<K> = std::collections::HashSet<K, std::hash::BuildHasherDefault<Quick>>;
/// A set of names, to look for in text.
pub struct Names<'w> { all: Set<&'w str>, first: [bool; 256] }
impl<'w> Names<'w> {
    pub fn new(all: impl IntoIterator<Item = &'w str>) -> Self {
        let mut names = Names { all: Default::default(), first: [false; 256] };
        for n in all { names.add(n); }
        names
    }
    /// False if it is there.
    pub fn add(&mut self, n: &'w str) -> bool { if let Some(&c) = n.as_bytes().first() { self.first[c as usize] = true } !n.is_empty() && self.all.insert(n) }
    pub fn is_empty(&self) -> bool { self.all.is_empty() }
    fn has(&self, n: &str) -> bool { self.all.contains(n) }
    /// Where they stand in a text as whole words, in order.
    pub fn places(&self, text: &str) -> Vec<(u32, &'w str)> {
        let mut out = vec![];
        // Looking for each of a few takes many bytes at a time, but the more they are the longer.
        if self.all.len() > 8 { self.find(text, |i, w| { out.push((i as u32, w)); false }); return out }
        const STEP: usize = 128;
        let (b, mark) = (text.as_bytes(), "›".as_bytes());
        for &w in &self.all {
            let (first, last, far) = (w.as_bytes()[0], w.as_bytes()[w.len() - 1], w.len() - 1);
            let mut look = |i: usize| {
                let (before, after) = (&b[..i], &b[(i + w.len()).min(b.len())..]);
                if b[i..].starts_with(w.as_bytes()) && (before.last().is_none_or(|c| !WORD[*c as usize]) || before.ends_with(mark)) && (after.first().is_none_or(|c| !WORD[*c as usize]) || after.starts_with(mark)) { out.push((i as u32, w)) }
            };
            let mut from = 0;
            while let Some(part) = b.get(from..from + STEP + far) {
                let (one, two): (&[u8; STEP], &[u8; STEP]) = (part[..STEP].try_into().unwrap(), part[far..].try_into().unwrap());
                let mut least = u8::MAX;
                for i in 0..STEP { least = least.min((one[i] ^ first) | (two[i] ^ last)) }
                if least == 0 { for i in 0..STEP { if one[i] == first && two[i] == last { look(from + i) } } }
                from += STEP;
            }
            for i in from..b.len() { if b[i] == first { look(i) } }
        }
        out.sort_unstable();
        out
    }
    /// Those that stand in a text as whole words and where, until `is` says yes to one.
    fn find(&self, text: &str, mut is: impl FnMut(usize, &'w str) -> bool) -> bool {
        // What stands between a module and a name has bytes like those of letters.
        let (b, mut i) = (text.as_bytes(), 0);
        let part = |i: usize| WORD[b[i] as usize] && (b[i] != 0xE2 || !b[i..].starts_with("›".as_bytes()));
        while i < b.len() {
            if !part(i) { i += if b[i] == 0xE2 { 3 } else { 1 }; continue }
            let start = i;
            while i < b.len() && part(i) { i += 1 }
            if self.first[b[start] as usize] && let Some(&w) = self.all.get(&text[start..i]) && is(start, w) { return true }
        }
        false
    }
    pub fn stand_in(&self, text: &str) -> bool { self.find(text, |_, _| true) }
}
/// The name of an item if the compiler or the prelude has that too. As long as the item is there it hides the other one, so
/// declarations with this name mean something else without it, though they look the same; see `shows`.
pub fn hides_built_in(item: &Item) -> Option<&str> {
    let name = modules::short(&item.name);
    (matches!(item.sig, Sig::Alias(_) | Sig::Struct(_) | Sig::Trait(_) | Sig::Use(_)) && (names::is_prelude(name) || modules::is_built_in(name))).then_some(name)
}
/// Is one of these names in what others see of this item? `text`: its own.
pub fn shows(item: &Item, text: &str, names: &Names) -> bool {
    if item.is_fn() { names.stand_in(&text[..text.find('{').unwrap_or(text.len())]) || names.stand_in(&format!("{:?}", item.sig)) } else { names.stand_in(text) }
}
/// The table of modules, which is the last of the items if there is one.
pub fn table(items: &[Item]) -> Option<&modules::Modules> { match &items.last()?.sig { Sig::Modules(m) => Some(m), _ => None } }
/// The items whose declaration means something else because it reaches one of those that `changed`: any mixture of `use`,
/// aliases and constants leads there. An `impl` among them is as good as another one. `text`: that of an item.
/// This goes by words, so it sees more than there is, but misses nothing between the two.
pub fn reached<'s>(items: &'s [Item], text: impl Fn(usize) -> &'s str, changed: &[usize]) -> Vec<usize> {
    let leads = |i: &Item| matches!(i.sig, Sig::Use(_) | Sig::Alias(_) | Sig::Const(_));
    let mut names = Names::new(changed.iter().map(|&i| &items[i]).filter(|i| leads(i)).map(|i| last_word(&i.name)));
    if names.is_empty() { return vec![] }
    spread(items, &text, leads, &mut names);
    // The body of a function says nothing about its declaration.
    let head = |i: &Item| match &i.sig {
        Sig::Fn(f) => format!("{:?} {:?} {:?}", f.params, f.ret, f.generics),
        s => format!("{s:?}"),
    };
    (0..items.len()).filter(|&i| !matches!(items[i].sig, Sig::Modules(_)) && names.stand_in(text(i)) && (leads(&items[i]) || names.stand_in(&head(&items[i])))).collect()
}
/// The types that have one of those that `changed` somewhere in them, in the same way. A function does not
/// say of all that it reaches that it uses them, see `Types::unmet`.
pub fn leading<'s>(items: &'s [Item], text: impl Fn(usize) -> &'s str, sigs: &'s Sigs, changed: impl Iterator<Item = SymId>) -> Vec<usize> {
    let mut names = Names::new(changed.filter(|&s| !matches!(sigs.signature(s), Some(Sig::Fn(_)))).map(|s| last_word(sigs.name(s))));
    if names.is_empty() { return vec![] }
    let mut found = spread(items, &text, |i| matches!(i.sig, Sig::Struct(_) | Sig::Use(_) | Sig::Alias(_) | Sig::Impl(_)), &mut names);
    found.retain(|&i| matches!(items[i].sig, Sig::Struct(_)));
    found
}
fn last_word(name: &str) -> &str { name.rsplit(|c: char| c != '_' && !c.is_alphanumeric()).next().unwrap_or("") }
/// The items for which `leads` and that have one of the `names` in them, or that of another one of these. Theirs are added.
fn spread<'s>(items: &'s [Item], text: &impl Fn(usize) -> &'s str, leads: impl Fn(&Item) -> bool, names: &mut Names<'s>) -> Vec<usize> {
    // A module can know it by another name.
    let table = table(items);
    let others = |i: &'s Item, names: &mut Names<'s>| if let Some(t) = table { for n in t.names_of(&i.name) { names.add(n); } };
    if table.is_some() { for i in items.iter().filter(|i| leads(i)) { if names.has(last_word(&i.name)) { others(i, names) } } }
    let mut found = vec![];
    let mut open: Vec<usize> = (0..items.len()).filter(|&i| leads(&items[i])).collect();
    loop {
        let before = open.len();
        open.retain(|&i| {
            let hit = names.stand_in(text(i)) || matches!(&items[i].sig, Sig::Use(p) if names.stand_in(p));
            if hit {
                found.push(i);
                // The type of an `impl` leads to what stands in that, as for `type Out = A;`.
                if let Sig::Impl(im) = &items[i].sig {
                    let (head, mut named) = (text(i).split(['{', ';']).next().unwrap_or(""), false);
                    im.around.this.walk(&mut |t| named |= matches!(t, Type::Of(_)));
                    if !named { names.add(last_word(&im.of.name)); }
                    for w in head.rsplit(" for ").next().unwrap_or("").split(|c: char| c != '_' && !c.is_alphanumeric()) { names.add(w); }
                } else { names.add(last_word(&items[i].name)); others(&items[i], names) }
            }
            !hit
        });
        if open.len() == before { return found }
        // A long chain is there in one order or in the other.
        open.reverse();
    }
}
impl Item {
    /// Does its declaration have code in it, whose names were not looked up when it was read?
    pub fn has_open_names(&self) -> bool {
        match &self.sig {
            Sig::Fn(f) => f.body.is_some() || f.fixed.is_some(),
            Sig::Const(c) => matches!(c.value, ConstValue::Text(_)),
            Sig::Struct(s) => s.variants.iter().flatten().any(|v| matches!(v.number, Some(ConstValue::Text(_)))),
            _ => false,
        }
    }
    /// Does it stand in this block, or is it that?
    pub fn is_in(&self, block: &str) -> bool { self.name == block || owner(&self.name) == block }
}
impl StructSig {
    /// Is it written like `struct Name(..)`, with fields that only its module sees?
    pub fn is_closed(&self) -> bool { self.variants.is_none() && self.form != Form::Named && self.fields.iter().any(|f| f.open < OPEN) }
}
impl Sig {
    /// Is it something that has names in it as a module does, so that `path::{self}` can mean it? An alias has not.
    pub(crate) fn holds(&self) -> bool { match self { Sig::Struct(s) => s.variants.is_some(), Sig::Trait(_) => true, _ => false } }
    /// Does this demand nothing of lifetimes, beyond what each reference in a call does? If all that a function names is like
    /// that and it keeps no references, no loan in it can last too long. What is not listed here is taken to demand something.
    pub(crate) fn is_quiet(&self) -> bool {
        let quiet = |g: &Option<Arc<Generics>>| g.as_ref().is_none_or(|g| g.is_quiet());
        match self {
            Sig::Fn(f) => quiet(&f.generics) && !f.params.iter().any(Type::has_static),
            Sig::Struct(s) => quiet(&s.generics),
            Sig::Alias(a) => quiet(&a.generics) && !a.ty.has_static(),
            Sig::Trait(t) => t.around.gen_.is_quiet() && t.supers.iter().all(|s| s.is_quiet()) && t.assoc.iter().all(|a| a.lives.is_empty() && a.bounds.iter().all(|b| b.is_quiet())),
            // A `static` may be a place to put something.
            Sig::Const(c) => !c.place || matches!(c.ty, Type::Prim(_)) || c.ty.lifetimes().is_empty(),
            // What they lead to has a name of its own.
            Sig::Use(_) | Sig::Modules(_) => true,
            Sig::Impl(i) => i.around.gen_.is_quiet() && i.of.lives.is_empty() && !i.of.parts().chain([&i.around.this]).chain(i.assoc.iter().map(|a| &a.1)).any(Type::has_static),
        }
    }
}
impl TraitSig {
    fn words<'a>(&'a self, out: &mut Vec<&'a str>) {
        out.extend(self.methods.iter().map(|m| &*m.name).chain(self.assoc.iter().map(|a| &*a.name)).filter(|w| !w.is_empty()))
    }
}
/// Find every item quickly, reading declarations but skipping over bodies.
/// Reports duplicate names, anything at top level that is not supported, and
/// unbalanced braces.
pub fn scan(src: &str) -> Result<Vec<Item>, Vec<Diag>> { scan::scan(src, false) }
pub use scan::{changed_body, kept::Kept};
/// The same for the text of several files, or one. `kept`: what is known since the last time.
pub fn scan_files(src: &str, parts: &files::Parts, kept: &mut Kept) -> Result<Vec<Item>, Vec<Diag>> {
    if parts.list.is_empty() { *kept = Kept::default(); scan::scan_made(src, false, !parts.made.is_empty()) } else { scan::kept::scan(src, parts, kept) }
}
/// The same for what `macros::expand` made, as `Parts::made` says it. `Sigs::marked` must say so too.
pub fn scan_made(src: &str) -> Result<Vec<Item>, Vec<Diag>> { scan::scan_made(src, false, true) }

#[derive(Clone, PartialEq, Eq, Debug)]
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

/// Size, alignment and number of scalars of a declared type without parameters, for the comparison with rustc in
/// `tests/layout.rs`. No program can ask for them.
#[doc(hidden)]
pub fn laid_out(name: &str, sigs: &Sigs) -> Option<(u64, u32, u64)> {
    let mut tt = types::Types::new(sigs);
    let t = tt.declare(sigs.lookup(name)?.0, vec![]).ok()?;
    let l = tt.layout(&types::Vars::default(), t);
    Some((l.size, l.align, l.scalars))
}

/// A function that no item stands for: one of the library, whose number is below
/// `LIBRARY` and which is always the same, or one that a struct brings along. The
/// others change with the declarations in `uses`. None for all other functions, and
/// for those of a struct that is declared wrongly.
pub fn provide(sym: SymId, sigs: &Sigs) -> Option<Lowered> {
    provided(sym, sigs, false)
}

/// Only the driver's one-shot check can discard code. Constant evaluation
/// can ask for the same function through `provide` and must get real IR.
pub fn provide_for_driver(sym: SymId, sigs: &Sigs) -> Option<Lowered> {
    provided(sym, sigs, sigs.check_only)
}

fn provided(sym: SymId, sigs: &Sigs, dependencies_only: bool) -> Option<Lowered> {
    if sym.0 < LIBRARY { return library::function(sym) }
    if let Some(from) = sigs.made_from(sym) {
        return match &*from {
            instance::Made::Copy { of, args } => {
                if is_std(*of) && !instance::is_net(*of)
                    && let Some(pre) = pre::get()
                    && let Some(low) = pre.closed_copy(sigs, sym, *of, args, dependencies_only) {
                    return Some(low)
                }
                copy(sym, *of, args, sigs)
            }
            instance::Made::Helper { of, which } => lower::helper(sym, of, *which, sigs),
            instance::Made::Closure(c) => {
                if let Some(Sig::Const(of)) = sigs.signature(c.within) { return closure_of_constant(sym, c.within, of, sigs) }
                sigs.code_of(sym)
            }
        };
    }
    let Helpers::Of(of) = sigs.syms.get(sym.0 as usize)?.helpers else { return None };
    let Helpers::First(first) = sigs.syms[of as usize].helpers else { return None };
    lower::helper(sym, &Type::Named(sigs.name(SymId(of)).into()), HELPERS[(sym.0 - first) as usize].0, sigs)
}
/// Can `provide` make this function?
pub fn is_provided(sym: SymId, sigs: &Sigs) -> bool {
    sym.0 < LIBRARY || instance::is_made(sym) || matches!(sigs.syms.get(sym.0 as usize), Some(Sym { helpers: Helpers::Of(_), .. }))
}

/// The function that a closure stands in. Whenever that is lowered, its closures get new code. One in a constant is made like
/// a copy, from the text of that.
pub fn closure_in(sym: SymId, sigs: &Sigs) -> Option<SymId> {
    match &*sigs.made_from(sym)? { instance::Made::Closure(c) => Some(c.within).filter(|c| !matches!(sigs.signature(*c), Some(Sig::Const(_)))), _ => None }
}

/// The function of the program that a provided one was written as, if there is one.
pub fn origin(sym: SymId, sigs: &Sigs) -> Option<SymId> {
    match &*sigs.made_from(sym)? {
        instance::Made::Copy { of, .. } => (!is_std(*of)).then_some(*of),
        instance::Made::Closure(c) => if instance::is_made(c.within) { origin(c.within, sigs) } else { Some(c.within) },
        instance::Made::Helper { .. } => None,
    }
}

/// The item that a provided function counts its line numbers from, and how many lines above
/// that item's own line it starts (for `#[derive(Clone)]`).
pub fn origin_line(sym: SymId, sigs: &Sigs) -> Option<(SymId, u32)> {
    if let Some(s) = origin(sym, sigs) { return Some((s, 0)) }
    let owner = if let Some(made) = sigs.made_from(sym) {
        let instance::Made::Helper { of, which: Helper::Clone } = &*made else { return None };
        let name = match of { Type::Named(n) => &**n, Type::Of(o) => &*o.name, _ => return None };
        sigs.look(name, false).filter(|(s, _)| !is_std(*s)).map(|(s, _)| s)?
    } else {
        let Some(Sym { helpers: Helpers::Of(of), .. }) = sigs.syms.get(sym.0 as usize) else { return None };
        let Helpers::First(first) = sigs.syms[*of as usize].helpers else { return None };
        if is_std(SymId(*of)) || HELPERS.get((sym.0 - first) as usize).is_none_or(|h| h.0 != Helper::Clone) { return None }
        SymId(*of)
    };
    let above = match sigs.signature(owner) { Some(Sig::Struct(s)) => s.clone_at.0, _ => 0 };
    Some((owner, above))
}

/// Is it wrong that a program needs some functions of the library together? Gives the one whose call shows it.
pub fn together(needs: impl Fn(SymId) -> bool) -> Option<(SymId, Diag)> {
    let why = "`capacity` is not supported in a program that also collects what comes from a list of closures, iterators or other values of which Pon does not know how large they are in Rust; leave it out";
    (needs(library::f::room_told) && needs(library::f::room_unsure)).then(|| (library::f::room_told, diag("unsupported", 0, 0, why.into())))
}
/// Why a function of a program without errors could not be provided: because a constant has no value with these types, or
/// because a generic function needs itself for ever larger types. Gives the name of the one at fault, if it is in the
/// program, and the error, whose place counts from its beginning. It has no end if it is the whole.
#[cold]
pub fn unmade(sym: SymId, sigs: &Sigs) -> (Option<&str>, Diag) {
    let of = origin(sym, sigs);
    let name = of.map(|s| sigs.name(s));
    if let Some(made) = sigs.made_from(sym) && let instance::Made::Copy { of, args } = &*made
        && let Some(Err(found)) = copied(sym, *of, args, sigs) && let Some(mut d) = found.into_iter().next()
        && matches!(d.code, "constant-overflow" | "recursive-constant" | "unsupported" | "too-deep" | "unknown-type")
        && let mut tt = types::Types::new(sigs) && !(d.code == "too-deep" && args.iter().any(|a| { let t = tt.known(a); tt.is_large(t) })) {
        if let Some(name) = name {
            let with: Vec<String> = args.iter().map(|a| { let t = tt.known(a); format!("`{}`", tt.show(&types::Vars::default(), t)) }).collect();
            d.message += &format!(" (in `{name}` with {})", with.join(", "));
        }
        return (name, d);
    }
    let m = format!("`{}` needs itself again for ever larger types; let it call itself with the types that it has, or use an enum or a `Vec` for what grows", name.unwrap_or("a function of the library"));
    (name, diag("endless-types", 0, 0, m))
}

/// The error that there is only in a copy for certain types.
#[cold]
pub(crate) fn copy_fails(sym: SymId, sigs: &Sigs) -> Option<Diag> {
    let made = sigs.made_from(sym)?;
    let instance::Made::Copy { of, args } = &*made else { return None };
    let d = copied(sym, *of, args, sigs)?.err()?.into_iter().next()?;
    matches!(d.code, "constant-overflow" | "recursive-constant" | "unsupported").then_some(d)
}

/// What profilers and debuggers show for a function: its name, without the types that it is made for.
pub fn label(sym: SymId, sigs: &Sigs) -> String {
    match sigs.made_from(sym).as_deref() {
        Some(instance::Made::Closure(c)) => format!("{}::{{closure#{}}}", label(c.within, sigs), c.number),
        Some(instance::Made::Helper { of, which }) => {
            let of: &str = match of { Type::Named(n) => n, Type::Of(o) => &o.name, _ => "closure" };
            format!("{of}::{{{}}}", format!("{which:?}").to_lowercase())
        }
        _ => if modules::is_twin(sigs.name(sym)) { modules::unnumbered(sigs.name(sym)).into_owned() } else { sigs.name(sym).to_string() },
    }
}

/// Add what `provide` knows and the functions of a program call, directly or not. Gives one that could not be made.
pub fn complete(funcs: &mut Vec<IrFn>, sigs: &Sigs) -> Option<SymId> {
    let mut have: Vec<SymId> = funcs.iter().map(|f| f.sym).collect();
    let mut i = 0;
    while i < funcs.len() {
        let called = funcs[i].insts.iter().filter_map(|i| match i { Inst::Call { callee, .. } | Inst::FnAddr(callee) => Some(*callee), _ => None });
        let all: Vec<SymId> = called.chain(funcs[i].tables.iter().flat_map(|t| t.funcs.iter().map(|f| f.1))).collect();
        for callee in all {
            if !is_provided(callee, sigs) || have.contains(&callee) { continue }
            have.push(callee);
            match provide(callee, sigs) { Some(l) => funcs.push(l.ir), None => return Some(callee) }
        }
        i += 1;
    }
    None
}

/// Check and lower one item. `text` is `&src[item.start..item.end]`. Pure and
/// thread-safe. An empty list of errors means that a declaration this item needs
/// is wrong, which is reported by the item that declares it.
pub fn lower_fn(text: &str, item: &Item, sigs: &Sigs) -> Result<Lowered, Vec<Diag>> {
    let Some(names) = sigs.modules else { return lowered(text, item, sigs) };
    if let Sig::Modules(_) = item.sig { return Ok(empty(names, vec![])) }
    // Every name goes through the modules; `Modules::renamed` tells which of them mean something else after an edit.
    lowered(text, item, sigs).map_err(modules::explain)
}
fn lowered(text: &str, item: &Item, sigs: &Sigs) -> Result<Lowered, Vec<Diag>> { types::as_needed(|| lowered_once(text, item, sigs)) }
fn lowered_once(text: &str, item: &Item, sigs: &Sigs) -> Result<Lowered, Vec<Diag>> {
    let Some(sym) = sigs.find(item.name.as_bytes(), lex::hash(item.name.as_bytes())) else {
        return Err(vec![diag("internal", 0, 0, format!("`{}` was never interned", item.name))]);
    };
    if text.len() > i32::MAX as usize {
        return Err(vec![diag("file-too-large", 0, 0, "functions over 2 GB are not supported".into())]);
    }
    let text = if item.name.contains("::?") { scan::NOTHING } else { text };
    let (mut p, start, attrs, line) = begin(text, &item.name, &item.sig, sigs);
    if !p.diags.is_empty() { return Err(finish(p.diags)) }
    let mut tt = types::Types::new(sigs);
    tt.tests = sigs.sees_tests(sym);
    match start {
        Some(item::Start::Const) if let Sig::Fn(f) = &item.sig && f.body.is_none() => {
            let what = Source { name: &item.name, line: item.line, col: item.col, is_test: false };
            let mut low = function(p, tt, what, sym, line - 1, Mode::Plain)?.0;
            let mut tt = types::Types::new(sigs);
            tt.tests = sigs.sees_tests(sym);
            let r = tt.value_of(sym, &[]);
            if tt.is_over() { return Err(given_up(&tt, None, text.as_bytes())) }
            if let Err(t) = r {
                let (mut p, ..) = begin(text, &item.name, &item.sig, sigs);
                item::const_header(&mut p.lx, &mut p.diags, &mut item::Header::default());
                let at = (p.lx.end + text[p.lx.end as usize..].len() as u32 - text[p.lx.end as usize..].trim_start().len() as u32, text.len() as u32 - 1);
                let mut diags = vec![];
                tt.report(t, at, text.as_bytes(), &mut diags);
                return Err(diags);
            }
            low.uses.extend(tt.all_uses());
            low.uses.sort_unstable_by_key(|s| s.0);
            low.uses.dedup();
            Ok(low)
        }
        Some(item::Start::Fn | item::Start::Const) if let Sig::Fn(_) = &item.sig => {
            let what = Source { name: &item.name, line: item.line, col: item.col, is_test: item.is_test };
            if item.is_fn() {
                let (low, plan) = function(p, tt, what, sym, line - 1, Mode::Plain)?;
                if !plan.again { return Ok(low) }
                // It was checked as if nobody knew what others hide. Now look at what that is.
                let (what, (p, ..)) = (Source { name: &item.name, line: item.line, col: item.col, is_test: item.is_test }, begin(text, &item.name, &item.sig, sigs));
                let mut tt = types::Types::new(sigs);
                (tt.in_copy, tt.tests) = (true, sigs.sees_tests(sym));
                let mut again = function(p, tt, what, sym, line - 1, Mode::Copy(&Arc::new(plan), None))?.0;
                again.uses.extend(low.uses);
                again.uses.sort_unstable_by_key(|s| s.0);
                again.uses.dedup();
                return Ok(again);
            }
            let name = (p.lx.start, p.lx.end);
            let (low, plan) = function(p, tt, what, sym, line - 1, Mode::Template)?;
            sigs.keep_plan(sym, plan);
            // Who calls it may never ask, and with type parameters nobody can.
            if let Sig::Fn(FnSig { generics: Some(g), .. }) = &item.sig && !g.opaque.is_empty() && g.types.is_empty() && sigs.revealed(sym, vec![]).is_none() && instance::was_cycle() {
                return Err(vec![diag("unknown-type", name.0, name.1, instance::endless(&item.name))]);
            }
            Ok(low)
        }
        Some(item::Start::Struct | item::Start::Enum) => {
            let (mut name, mut at) = Default::default();
            let sig = item::struct_decl(&mut p.lx, &mut p.diags, start == Some(item::Start::Enum), &attrs, p.scope.mods, if p.scope.mods.is_some() { &item.name[..item.name.len() - modules::short(&item.name).len()] } else { "" }, None, &mut name, &mut at);
            (tt.declaring, tt.at) = (Some(sym), name);
            if p.diags.is_empty() && let Some(StructSig { derives, .. }) = sig && let Err(t) = tt.enter(sym, derives) { tt.report(t, name, text.as_bytes(), &mut p.diags) }
            let args = tt.frame.env.clone();
            if p.diags.is_empty() {
                match tt.declare(sym, args) {
                    Err(fault) => p.diags.extend(tt.explain(fault, name, attrs.derive, &at, text.as_bytes())),
                    Ok(t) => {
                        if attrs.repr.is_transparent() && let Some((s, e)) = attrs.repr.at && let Some(st) = tt.as_struct(t) {
                            let is_nothing = |ty: types::Tv| {
                                let ty = tt.vars.settle(ty);
                                ty == types::UNIT
                                    || tt.get(ty).is_some_and(|d| d.kind == types::Kind::Array && d.len == 0 && matches!(tt.vars.settle(d.elem), types::UNIT | types::BOOL | types::I8 | types::U8))
                                    || tt.as_struct(ty).is_some_and(|s| is_std(s.sym) && sigs.name(s.sym) == "PhantomData")
                            };
                            let fields = tt.fields_of(st);
                            let bad = if let Some(variants) = sig.as_ref().and_then(|s| s.variants.as_ref()) {
                                variants.len() > 1 || tt.variants_of(st).iter().any(|v| fields[v.first as usize..][..v.count as usize].iter().filter(|f| !is_nothing(f.ty)).count() >= 2)
                            } else {
                                fields.iter().filter(|f| !is_nothing(f.ty)).count() >= 2
                            };
                            if bad { p.diags.push(diag("unsupported", s, e, item::ONE_FIELD.into())) }
                        }
                        if tt.sigs.defaults > 0 && p.diags.is_empty() && let Some(g) = tt.generics_of(sym) && let Err(t) = tt.check_defaults(g) { tt.report(t, name, text.as_bytes(), &mut p.diags) }
                        let mut say = |at: (u32, u32), m: Option<String>| if let Some(m) = m && p.diags.is_empty() { p.diags.push(diag(formed::code(&m), at.0, at.1, m)) };
                        say(name, tt.said_twice(tt.bounds_of(sym)).or_else(|| tt.ill_formed_bounds(tt.bounds_of(sym))));
                        if tt.is_strict() { for (f, at) in tt.as_struct(t).map_or(vec![], |s| tt.fields_of(s).iter().map(|f| f.ty).collect()).into_iter().zip(&at) { say(at.ty, tt.ill_formed(f)) } }
                        // Only for what a field asks to last for ever: the rest follows by itself.
                        if p.diags.is_empty() && !tt.blocked && let Some(Sig::Struct(s)) = sigs.signature(sym) && let Some(g) = &s.generics && let Err((code, m)) = flow::formed(&mut tt, sym, flow::Header::Fields(s, g), name) { p.diags.push(diag(code, name.0, name.1, m)) }
                    }
                }
            }
            declared(p, &tt, sym)
        }
        Some(item::Start::Const | item::Start::Static) => {
            let mut at = item::ConstAt::default();
            let sig = item::const_decl(&mut p.lx, &mut p.diags, &mut p.scope, &mut at, start == Some(item::Start::Static));
            if let Some(mut sig) = sig && p.diags.is_empty() {
                // Here `Self` has lost what the header of the block gives it, as in `impl P<'static>`.
                if let Some(Sig::Const(known)) = tt.sigs.signature(sym) { sig.ty = known.ty.clone() }
                p.diags.extend(tt.declare_const(sym, &sig, &at, text));
                if p.diags.is_empty() && let Ok(t) = tt.resolve(&sig.ty, "", types::At::Fn) && tt.is_strict() && let Some(m) = tt.ill_formed(t) { p.diags.push(diag("missing-trait", at.ty.0, at.ty.1, m)) }
            }
            declared(p, &tt, sym)
        }
        Some(item::Start::Use) => declared(p, &tt, sym),
        // The rest was read by `scan`, which leaves to this what needs other declarations.
        Some(_) => { block::check(&mut p, &mut tt, sym, text); declared(p, &tt, sym) }
        None => Err(finish(p.diags)),
    }
}

/// Read what comes before the name of an item: its attributes and keyword, with the lines before that.
fn begin<'t>(text: &'t str, name: &'t str, sig: &Sig, sigs: &'t Sigs) -> (parse::Parser<'t>, Option<item::Start>, item::Attrs, u32) {
    let owner = Some(owner(name)).filter(|o| !o.is_empty());
    let mut p = parse::Parser::new(text, owner);
    p.lx.marked = sigs.marked;
    // The library is in none of the modules, whatever their names mean.
    let mods = sigs.at(name).filter(|_| !name.starts_with("::"));
    if let Sig::Fn(FnSig { generics: Some(g), .. }) = sig && let Some(a) = &g.around {
        p.scope = written::Scope::inside(owner, Some(a));
        p.scope.gen_.around = Some(a.clone());
    }
    p.scope.mods = mods;
    if let Some((m, _)) = mods { p.blocks = m.blocks_in(name) }
    let (mut attrs, mut line) = (item::Attrs::default(), 0);
    p.lx.next();
    while matches!(p.lx.tok, lex::T::Hash | lex::T::OuterDoc) {
        if p.lx.tok == lex::T::OuterDoc { p.lx.next() } else if !item::attribute(&mut p.lx, &mut p.diags, &mut attrs) { return (p, None, attrs, 0) }
    }
    let start = item::item_start(&mut p.lx, &mut p.diags, &mut attrs, &mut line, owner.is_some(), None);
    // As in Rust, that is only worth a warning there.
    if attrs.danger { p.unsafe_blocks.push((0, u32::MAX)) }
    (p, if start == Some(item::Start::ConstFn) { Some(item::Start::Fn) } else { start }, attrs, line)
}
/// The code of a `const fn` or constant without type parameters, from its text.
fn of_text(sym: SymId, text: &str, sigs: &Sigs) -> Option<Lowered> {
    let sig = sigs.signature(sym)?;
    types::as_needed(|| {
        let (p, _, _, line) = begin(text, sigs.name(sym), sig, sigs);
        let what = Source { name: sigs.name(sym), line, col: 0, is_test: false };
        let mut tt = types::Types::new(sigs);
        tt.from_text = true;
        function(p, tt, what, sym, line - 1, Mode::Plain).ok().map(|l| l.0)
    })
}
/// Why there can be no pointers in a program that asks for places which its values may not get here.
const ELSEWHERE: &str = "a type of this program has a `#[repr(align(..))]`, and its values may have another place and size here, so raw pointers and showing where something is are not supported in this program";
/// A pointer in a function of such a program.
#[cold]
#[inline(never)]
fn no_pointers(p: &mut parse::Parser, c: &check::Checked, tt: &types::Types) {
    if let Some(n) = (0..p.nodes.len().min(c.tys.len())).find(|i| tt.has_pointer(&c.vars, c.tys[*i], &mut vec![])).map(|i| p.nodes[i]) {
        p.diags.push(diag("unsupported", n.start, n.end, ELSEWHERE.into()));
    }
}
/// Is there such a type? What was made with another answer is worth nothing.
pub fn asks_for_place(items: &[Item]) -> bool { items.iter().any(|i| matches!(&i.sig, Sig::Struct(s) if s.repr & item::ALIGN != 0)) }

/// The function `of` for these types. None if there is something wrong with it, which it reports itself.
fn copy(sym: SymId, of: SymId, args: &[Type], sigs: &Sigs) -> Option<Lowered> {
    copied(sym, of, args, sigs)?.map_err(|why| if let Some(d) = why.first() { instance::not_made(sym, d) }).ok()
}
fn copied(sym: SymId, of: SymId, args: &[Type], sigs: &Sigs) -> Option<Result<Lowered, Vec<Diag>>> { types::as_needed(|| copied_once(sym, of, args, sigs)) }
fn copied_once(sym: SymId, of: SymId, args: &[Type], sigs: &Sigs) -> Option<Result<Lowered, Vec<Diag>>> {
    let sig = sigs.signature(of)?;
    let Sig::Fn(f @ FnSig { body: Some(body), .. }) = sig else { return None };
    if is_std(of) && sigs.asks_for_place() && sigs.name(of) == "fmt_pointer" { return Some(Err(vec![diag("unsupported", 0, 0, ELSEWHERE.into())])) }
    let name = if is_std(of) { format!("::{}", sigs.name(of)) } else { sigs.name(of).to_string() };
    let (built, plan) = if is_std(of) && let Some(text) = instance::forwarded(sigs.name(of), args, &body.text) {
        // The calls recorded for the default body do not occur in the forwarder.
        (Some(text), Arc::default())
    } else {
        let built = body.text.strip_suffix(';').filter(|_| is_std(of) && !f.is_constant()).map(|head| format!("{head}{}", instance::built(sigs.name(of))));
        (built, sigs.plan(of)?)
    };
    let prepared = if is_std(of) && built.is_none() { pre::get().and_then(|pre| pre.header(of)) } else { None };
    let (p, line) = if let Some(header) = prepared {
        header.begin(&body.text, &name, sigs.marked)
    } else {
        let (p, start, _, line) = begin(built.as_deref().unwrap_or(&body.text), &name, sig, sigs);
        if !matches!(start, Some(item::Start::Fn | item::Start::Const)) { return None }
        (p, line)
    };
    let mut tt = types::Types::new(sigs);
    // Already the types that it is made for may be met here first, and their fields are seen as in the function.
    (tt.in_copy, tt.home) = (true, p.scope.mods.map_or(0, |m| m.1));
    let env: Vec<types::Tv> = args.iter().map(|t| tt.known(t)).collect();
    // Two values with a size never have one address. For the others it depends on what is around them.
    if is_std(of) && sigs.asks_for_place() && sigs.name(of) == "ptr_eq" && env.first().is_some_and(|t| tt.is_unsized(*t) || tt.layout(&tt.vars, *t).size == 0) {
        return Some(Err(vec![diag("unsupported", 0, 0, ELSEWHERE.into())]))
    }
    if env.first().is_some_and(|t| tt.is_object(*t)) && let Some(k) = tt.place_in_table(of, &env) { return lower::through_table(sym, k, tt).map(Ok) }
    tt.frame = types::Frame { env, std: is_std(of), bounds: tt.bounds_of(of), of: Some(of) };
    tt.used(of);
    // The driver knows on which line `of` stands.
    let what = Source { name: &name, line, col: body.col, is_test: false };
    let made = function(p, tt, what, sym, line - 1, Mode::Copy(&plan, prepared));
    #[cfg(debug_assertions)]
    if let Err(e) = &made && std::env::var("PON_WHY").is_ok() { eprintln!("copy of {name}: {e:?} {:?}", sigs.lost()) }
    Some(made.map(|l| l.0))
}

/// The result for an item that has no code.
fn declared(p: parse::Parser, tt: &types::Types, sym: SymId) -> Result<Lowered, Vec<Diag>> {
    if tt.is_over() { let text = p.lx.src; return Err(given_up(tt, Some(p.diags), text)) }
    if !p.diags.is_empty() || tt.blocked { return Err(finish(p.diags)) }
    Ok(empty(sym, tt.all_uses()))
}
fn empty(sym: SymId, uses: Vec<SymId>) -> Lowered {
    let block = Block { start: 0, end: 0, term: Term::Return(None), loop_depth: 0 };
    let ir = IrFn {
        raw_access: false, sym, locals: vec![], param_count: 0, ret: Ty::Unit, insts: vec![], blocks: vec![block], slots: vec![], promises: vec![], mixes: false, strs: vec![], tables: vec![],
    };
    Lowered { ir, callees: vec![], uses }
}

/// Where a function stands.
struct Source<'t> { name: &'t str, line: u32, col: u32, is_test: bool }
/// How it is looked at.
enum Mode<'m> {
    /// It has no type parameters.
    Plain,
    /// For all types that its bounds allow. That checks it, and gives a plan for its copies.
    Template,
    /// For the types in the frame, with the plan that was made.
    Copy(&'m Arc<check::Plan>, Option<&'static pre::Header>),
}

/// A function, of which attributes and `fn` have been read.
fn function(p: parse::Parser, mut tt: types::Types, item: Source, sym: SymId, line: u32, mode: Mode) -> Result<(Lowered, check::Plan), Vec<Diag>> {
    let text = p.lx.src;
    let r = function_in(p, &mut tt, item, sym, line, mode);
    if tt.is_over() { Err(given_up(&tt, r.err(), text)) } else { r }
}
/// The only error of an item for which something has no end: what was found from there on means nothing.
#[cold]
fn given_up(tt: &types::Types, found: Option<Vec<Diag>>, text: &[u8]) -> Vec<Diag> {
    let Some((what, at)) = tt.over() else { return found.unwrap_or_default() };
    if let Some(d) = found.into_iter().flatten().find(|d| d.code == "too-deep") { return vec![d] }
    let line = text.iter().position(|c| matches!(c, b'{' | b';' | b'\n')).unwrap_or(text.len()) as u32;
    let (start, end) = if at.0 < at.1 && at.1 as usize <= text.len() { at } else { (0, line) };
    vec![diag(what.code(), start, end, what.message().into())]
}
fn parse_body(p: &mut parse::Parser, h: &item::Header, bare: bool) -> u32 {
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
    let body = if bare { p.lx.next(); 0 } else if h.constant { p.value() } else { let body = p.block(true); p.before(&list, body) };
    if p.lx.tok != lex::T::Eof && !p.fatal {
        p.diags.push(item::unexpected(&p.lx, "the end of the function"));
        p.fatal = true;
    }
    if !bare { p.only_conditions(body, false) }
    body
}

fn function_in(mut p: parse::Parser, tt: &mut types::Types, item: Source, sym: SymId, line: u32, mode: Mode) -> Result<(Lowered, check::Plan), Vec<Diag>> {
    p.allows = tt.sigs.allows(tt.frame.of.unwrap_or(sym));
    tt.home = p.scope.mods.map_or(0, |m| m.1);
    let known = sigs_fixed(tt.sigs, sym);
    let (mut parsed, signature);
    let (h, sig) = if let Mode::Copy(_, Some(header)) = mode {
        (&header.h, header.sig)
    } else {
        parsed = item::Header { scope: std::mem::take(&mut p.scope), may_end: matches!(mode, Mode::Template), ..Default::default() };
        if known == Some(true) { item::const_header(&mut p.lx, &mut p.diags, &mut parsed) } else { item::header(&mut p.lx, &mut p.diags, &mut parsed) }
        if !p.diags.is_empty() { return Err(finish(p.diags)) }
        if tt.sigs.defaults > 0 && !tt.frame.std { defaults::fill_header(tt.sigs, &mut parsed) }
        signature = parsed.sig();
        p.scope = written::Scope { declare: 0, ..std::mem::take(&mut parsed.scope) };
        (&parsed, &signature)
    };
    tt.at = h.name;
    if let Mode::Template = mode && let Err(t) = tt.enter(sym, 0) { tt.report(t, h.name, p.lx.src, &mut p.diags) }
    if let Mode::Plain = mode {
        let g = &p.scope.gen_;
        let wrong = g.lasting.iter().find_map(|l| tt.resolve_unsized(&l.0).err()).or_else(|| g.bounds.iter().find_map(|b| tt.resolve_unsized(&b.ty).and_then(|t| tt.trait_ref(t, &b.of)).err()));
        if let Some(t) = wrong { tt.report(t, h.name, p.lx.src, &mut p.diags) }
    }
    if tt.sigs.twins > 0 && !matches!(mode, Mode::Copy(..)) && modules::is_twin(item.name) && let Some(m) = tt.has_twin(sym) { p.diags.push(diag("duplicate-name", h.name.0, h.name.1, m)) }
    let bare = p.lx.tok == lex::T::Semi;
    if bare && let Some(q) = h.params.iter().find(|q| q.apart || q.mutable) {
        p.diags.push(diag("syntax", q.name.0, q.name.1, "a function without a body can only name its parameters; write a name, without `mut` or a pattern".into()));
    }
    let body = match mode {
        Mode::Copy(_, Some(header)) => header.parse_body(&mut p),
        _ => parse_body(&mut p, h, bare),
    };
    if p.fatal { return Err(finish(p.diags)) }
    let owner = p.scope.owner.unwrap_or("");
    let mut params = List::with_room(h.params.len());
    let hidden = sig.generics.as_ref().map_or(0, |g| g.opaque.len());
    if tt.frame.of.is_none() { tt.frame.of = Some(sym) }
    let of = tt.frame.of.unwrap_or(sym);
    (tt.checked, tt.hiding) = (Some((of, tt.frame.env.clone())), vec![types::UNIT; hidden]);
    // Only where there is a body must its values have a size, but always what is a part of them.
    let mut in_header = |t: &Type, at| if bare && matches!(t, Type::Param(_) | Type::Assoc(_)) && let Ok(t) = tt.resolve_unsized(t) { t } else { tt.in_header(t, owner, at, p.lx.src, &mut p.diags) };
    for q in &h.params { params.push(in_header(&q.ty, q.ty_at)) }
    let mut ret = in_header(&h.ret, h.ret_at);
    // Its type cannot need its value.
    if h.constant && p.diags.is_empty() && (tt.cycle.take().is_some() || tt.starts_too_deep()) { p.diags.push(types::needs_itself(h.ret_at)) }
    if !tt.vars.0.is_empty() {
        for t in params.iter_mut().chain([&mut ret]) { *t = tt.closed(*t) }
        tt.close_bounds();
    }
    if sig.typed && p.diags.is_empty() && !matches!(mode, Mode::Copy(..)) && let Some(this) = p.scope.self_type() {
        // A `Box` or `Rc` of the program is another type.
        let mut t = tt.get(params[0]).filter(|_| tt.is_ref(params[0])).map_or(params[0], |d| tt.find(d.elem));
        for _ in 0..item::holders(&sig.params[0], &this).unwrap_or(0) {
            match tt.owner(t) { Some((s, to)) if tt.sigs.name(s) != "Weak" => t = to, _ => { p.diags.push(item::odd_self(h.params[0].ty_at)); break } }
        }
    }
    // A signature made only of primitives has no bounds or lifetimes to check.
    let plain = sig.is_plain();
    if !plain && p.diags.is_empty() && !matches!(mode, Mode::Copy(..)) && !tt.frame.std {
        // What is hidden has only what is said of it.
        let shown = if hidden > 0 && tt.is_strict() {
            let before = (tt.checked.take(), tt.hides);
            let t = tt.resolve(&h.ret, owner, types::At::Fn).unwrap_or(types::ERR);
            (tt.checked, tt.hides) = before;
            t
        } else { ret };
        // A `self` is what the header of the block says.
        let types = h.params.iter().map(|q| q.ty_at).zip(params.iter().copied()).skip(h.has_self as usize).chain([(h.ret_at, shown)]);
        let wrong = if tt.is_strict() { types.into_iter().find_map(|(at, t)| Some((at, tt.ill_formed(t)?))) } else { None };
        // Nobody but the functions of an `impl` without a trait looks at what that is for.
        if let Some(a) = sig.generics.as_ref().and_then(|g| g.around.as_ref()).filter(|a| a.of.is_none() && a.this != Type::Param(0)) {
            tt.in_header(&a.this, owner, h.name, p.lx.src, &mut p.diags);
            if !p.diags.is_empty() { return Err(finish(p.diags)) }
        }
        let wrong = wrong.or_else(|| Some((h.name, tt.ill_formed_header(sig.generics.as_deref()?)?)));
        if let Some((at, m)) = wrong { p.diags.push(diag(formed::code(&m), at.0, at.1, m)) }
        if !matches!(mode, Mode::Template) && p.diags.is_empty() && let Some(g) = sig.generics.as_deref().filter(|g| !g.bounds.is_empty() || !g.loose.is_empty() || !g.lasting.is_empty()) && let Err(t) = tt.where_types(sym, g) {
            tt.report(t, h.name, p.lx.src, &mut p.diags);
        }
        if p.diags.is_empty() {
            let block = sig.generics.as_ref().and_then(|g| g.around.as_ref()).filter(|a| a.of.is_none() && a.this != Type::Param(0) && tt.block_demands(a));
            let own = tt.function_demands(sig, h.constant);
            for of in block.map(|a| flow::Header::Block(a)).into_iter().chain(own.then_some(flow::Header::Function(sig))) {
                if p.diags.is_empty() && !tt.blocked && let Err((code, m)) = flow::formed(tt, sym, of, h.name) { p.diags.push(diag(code, h.name.0, h.name.1, m)) }
            }
        }
    }
    if !plain && p.diags.is_empty() && !matches!(mode, Mode::Copy(..)) {
        let mut all = vec![];
        tt.lifetimes(&sig.ret, &mut all);
        for g in sig.generics.iter().filter(|g| !g.opaque.is_empty()) {
            all.extend(g.lasting.iter().filter(|l| matches!(l.0, written::Type::Opaque(_))).map(|l| l.1));
            for of in g.opaque.iter().flatten().filter(|b| tt.look(&b.name).is_some_and(|t| instance::calls(t.0).is_none())) {
                for t in of.args.iter().chain(of.assoc.iter().map(|a| &a.1)) { tt.lifetimes(t, &mut all) }
            }
        }
        if all.contains(&written::ANON) && let Err(n) = tt.elided(sig) { p.diags.push(item::no_lifetime(n, h.ret_at)) }
    }
    if !plain && p.diags.is_empty() && !tt.frame.std && !matches!(mode, Mode::Copy(..)) && let Some(t) = if h.constant { tt.leaves(&sig.ret, false) } else { tt.result_leaves(sig) } { tt.report(t, h.ret_at, p.lx.src, &mut p.diags) }
    // The header of an `impl` for a trait is looked at by itself.
    if p.diags.is_empty() && !tt.frame.std && !matches!(mode, Mode::Copy(..)) && let Some(a) = sig.generics.as_ref().and_then(|g| g.around.as_ref()) && a.of.is_none()
        && let Type::Of(of) = &a.this && let Some(t) = of.args.iter().find_map(|t| tt.leaves(t, true)) { tt.report(t, h.name, p.lx.src, &mut p.diags) }
    if p.diags.is_empty() && lower::by_address(tt, &types::Vars::default(), &params, ret).is_none() {
        let m = "the parameters of this function need more than 8 registers; put some of them together in a struct".into();
        p.diags.push(diag("unsupported", h.name.0, h.name.1, m));
    }
    if ret != types::UNIT && ret != types::NEVER && tt.sigs.starts(sym) && p.diags.is_empty() {
        let mut success = ret;
        while let &[ok, error] = tt.parts(success, types::Kind::Result) {
            if !tt.is_debug(&types::Vars::default(), error) && !tt.finds(error, Known::Debug) {
                let m = format!("an error that leaves `{}` is printed, but `{}` does not derive `Debug`", item.name, tt.show(&types::Vars::default(), error));
                p.diags.push(diag("not-printable", h.ret_at.0, h.ret_at.1, m));
                break;
            }
            success = ok;
        }
        if success != types::UNIT && !tt.as_struct(success).is_some_and(|s| is_std(s.sym) && tt.sigs.name(s.sym) == "ExitCode") {
            p.diags.push(diag(if item.is_test { "bad-test" } else { "bad-main" }, h.ret_at.0, h.ret_at.1, "expected (), ExitCode or a Result with one of those success types".into()));
        }
    }
    if bare { return declared(p, tt, sym).map(|l| (l, check::Plan::default())) }
    if let Mode::Copy(plan, _) = mode { tt.copying = Some(types::Copying { plan: plan.clone(), within: sym, made: vec![] }) }
    let mut c = check::Checker::new(&mut p, tt, ret);
    if hidden > 0 { ret = c.hide(of, &h.ret, h.ret_at) }
    (c.is_template, c.plan) = (matches!(mode, Mode::Template), if let Mode::Copy(plan, _) = mode { Some(&**plan) } else { None });
    c.function(h, &params, body);
    let mut checked = c.done();
    if let Mode::Copy(plan, _) = mode { checked.lasting.clone_from(&plan.lasting) }
    tt.vars = checked.vars.clone();
    tt.wants.clear();
    if tt.sigs.asks_for_place() && !is_std(sym) && !matches!(mode, Mode::Copy(..)) && p.diags.is_empty() && !tt.blocked { no_pointers(&mut p, &checked, tt) }
    tt.weigh();
    if tt.is_over() { return Err(finish(p.diags)) }
    if tt.unmet {
        for i in 0..checked.tys.len() { tt.touch(checked.tys[i]) }
        for i in 0..checked.decls.len() { tt.touch(checked.decls[i].ty) }
        if types::was_missed() { return Err(vec![]) }
    }
    if h.constant && !matches!(mode, Mode::Copy(..)) && (tt.may_hold_cell(&tt.vars, ret) || tt.owns(&tt.vars, ret)) && p.diags.is_empty() && !tt.blocked {
        let shows = consts::shows_cell(&p, consts::Typed { tys: &checked.tys, vars: &tt.vars, tt, wraps: None }, body);
        if tt.unmet && types::was_missed() { return Err(vec![]) }
        tt.sigs.keep_cell(sym, shows);
    }
    if known.is_some() && !matches!(mode, Mode::Copy(..)) && p.diags.is_empty() && !tt.blocked { p.diags.extend(fixed::wrong(&p, &checked, tt, h.constant, body, false)) }
    let plan = if let Mode::Copy(plan, _) = mode { Some(&**plan) } else { None };
    if checked.needs_flow && !tt.blocked && (plan.is_none() || !checked.inner.is_empty()) {
        // An unscanned item can start on line one even with leading attributes.
        flow::check(&mut p, &mut checked, tt, (sym, sig, ret), body, item.line.saturating_sub(line), plan)
    }
    if p.risky && !matches!(mode, Mode::Copy(..)) && !is_std(sym) && p.diags.is_empty() && !tt.blocked {
        p.diags.extend(certain::wrong(&p, &checked, &tt, body, params.len()));
    }
    if !p.diags.is_empty() || tt.blocked || tt.unmet && types::was_missed() { return Err(finish(p.diags)) }
    if let Mode::Template = mode {
        let plan = checked.plan(tt);
        for s in checked.callees.all { tt.uses.add(s); }
        for c in &checked.calls { tt.used(c.sym) }
        return declared(p, tt, sym).map(|l| (l, plan));
    }
    if tt.hides {
        let plan = check::Plan { again: true, ..checked.plan(tt) };
        return declared(p, tt, sym).map(|l| (l, plan));
    }
    let hides: Vec<Type> = tt.hiding.iter().map(|t| tt.write(*t)).collect();
    if !checked.calls.is_empty() || !checked.inner.is_empty() { checked.settle(&mut p, tt, sym) }
    if !p.diags.is_empty() || tt.blocked || tt.is_over() { return Err(finish(p.diags)) }
    let sigs = tt.sigs;
    // Only a one-shot check discards the body. A daemon can build after a
    // check, and constant evaluation can still need code during a check.
    let low = if sigs.check_only && matches!(mode, Mode::Plain) && !h.constant && known.is_none() && hidden == 0
        && lower::scalar_body(&p, &checked, &params, ret) {
        Some(empty(sym, tt.all_uses()))
    } else {
        // Lowering can still find something that is not supported.
        lower::lower(&mut p, &mut checked, tt, &params, ret, body, sym, (line, item.col)).filter(|_| p.diags.is_empty())
    };
    let Some(low) = low else { return Err(finish(p.diags)) };
    if tt.blocked || tt.unmet && types::was_missed() { return Err(vec![]) }
    if hidden > 0 { sigs.keep_hidden(sym, hides) }
    Ok((low, check::Plan::default()))
}

/// The code of a closure in the value of the constant `of`.
#[cold]
fn closure_of_constant(sym: SymId, of: SymId, sig: &ConstSig, sigs: &Sigs) -> Option<Lowered> {
    let ConstValue::Text(text) = &sig.value else { return None };
    types::as_needed(|| {
        let mut tt = types::Types::new(sigs);
        tt.tests = sigs.sees_tests(of);
        tt.home = sigs.modules().map_or(0, |m| m.stands(sigs.name(of)));
        let ty = tt.resolve(&sig.ty, "", types::At::Fn).ok()?;
        let around = of_value(text, ty, (owner(sigs.name(of)), of), &tt).ok()?;
        let mut low = sigs.code_of(sym)?;
        low.uses.push(of);
        low.uses.extend(around.uses);
        low.uses.extend(tt.all_uses());
        low.uses.sort_unstable_by_key(|s| s.0);
        low.uses.dedup();
        Some(low)
    })
}

/// The code of a function that gives the value of a constant expression of type `ty`.
/// `of`: which one that is, or `NOBODY`.
fn of_value(text: &str, ty: types::Tv, owner: (&str, SymId), outer: &types::Types) -> Result<Lowered, Vec<Diag>> {
    types::as_needed(|| {
        let mut tt = types::Types::new(outer.sigs);
        let r = of_value_in(text, ty, owner, outer, &mut tt);
        if tt.is_over() { Err(given_up(&tt, r.err(), text.as_bytes())) } else { r }
    })
}
fn of_value_in<'s>(text: &str, ty: types::Tv, (owner, of): (&str, SymId), outer: &types::Types<'s>, tt: &mut types::Types<'s>) -> Result<Lowered, Vec<Diag>> {
    let mut p = parse::Parser::new(text, Some(owner).filter(|o| !o.is_empty()));
    p.lx.marked = tt.sigs.marked;
    p.allows = tt.sigs.allows(of);
    p.scope.mods = outer.modules();
    p.lx.made = outer.home == modules::NOWHERE;
    let e = p.only_expr();
    if p.fatal { return Err(finish(p.diags)) }
    tt.home = outer.home;
    // Only what was written says which lifetimes a pointer to a function links.
    let said = match tt.sigs.signature(of) { Some(Sig::Const(c)) => tt.resolve(&c.ty, "", types::At::Fn).ok(), _ => None };
    let ty = said.unwrap_or_else(|| tt.known(&outer.write(ty)));
    let mut c = check::Checker::new(&mut p, tt, ty);
    c.constant(e, ty);
    let mut checked = c.done();
    tt.vars = checked.vars.clone();
    tt.wants.clear();
    if tt.sigs.asks_for_place() && p.diags.is_empty() && !tt.blocked { no_pointers(&mut p, &checked, tt) }
    if p.diags.is_empty() && !tt.blocked { p.diags.extend(fixed::wrong(&p, &checked, tt, true, e, of == instance::NOBODY)) }
    let sym = instance::NOBODY;
    if p.risky && !checked.inner.is_empty() && !tt.blocked && p.diags.is_empty() {
        p.diags.extend(certain::wrong(&p, &checked, tt, e, 0));
    }
    if checked.needs_flow && !tt.blocked && p.diags.is_empty() {
        let mut sig = FnSig::default();
        if !checked.inner.is_empty() && let Some(Sig::Const(c)) = tt.sigs.signature(of) {
            sig.ret = c.ty.clone();
            written::each_life(&mut sig.ret, &|_| 0, &mut |l| if *l == written::ANON { *l = written::STATIC });
        }
        flow::check(&mut p, &mut checked, tt, (sym, &sig, ty), e, 0, None)
    }
    if !p.diags.is_empty() || tt.blocked { return Err(finish(p.diags)) }
    checked.settle(&mut p, tt, of);
    if !p.diags.is_empty() || tt.blocked { return Err(finish(p.diags)) }
    let at = match tt.sigs.signature(of) { Some(Sig::Const(c)) => (c.at.0.wrapping_neg(), c.at.1), _ => (0, 0) };
    lower::lower(&mut p, &mut checked, tt, &[], ty, e, of, at).ok_or_else(|| finish(p.diags))
}

/// Is it a constant of a trait or `impl`, or (false) a `const fn`? None for everything else.
fn sigs_fixed(sigs: &Sigs, sym: SymId) -> Option<bool> { sigs.function(sym)?.fixed.as_ref().map(|f| f.constant) }

/// Reports beyond this many are dropped.
const MAX_DIAGS: usize = 50;
/// How many types, declarations or implementations may stand in each other, the same as in Rust. `robustness.rs` sees
/// that a thread has room for that.
pub(crate) const MAX_LEVELS: u32 = 128;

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

/// Does it say `std`? This looks for `td`, which hardly any other word has, in many bytes at a time.
fn has_std(src: &str) -> bool {
    let s = src.as_bytes();
    let mut from = 0;
    while let Some(b) = s[from..].first_chunk::<129>() {
        let mut any = false;
        for i in 0..128 { any |= (b[i] == b't') & (b[i + 1] == b'd'); }
        if any && s[from.saturating_sub(1)..from + 129].windows(3).any(|w| w == b"std") { return true }
        from += 128;
    }
    s[from.saturating_sub(1)..].windows(3).any(|w| w == b"std")
}
#[test]
fn std_is_found() {
    for n in 0..300 {
        for m in [0, 1, 2, 125, 200] {
            let (a, b) = ("s td st d ".repeat(30), "tds".repeat(70));
            let s = format!("{}std{}", &a[..n], &b[..m]);
            assert!(has_std(&s), "{n} {m}");
            assert!(!has_std(&s.replace("std", "sdt")) || s.replace("std", "sdt").contains("std"), "{n} {m}");
        }
    }
}

/// Inspect expanded declarations, including imports under aliases. Avoid a
/// second lexical pass on programs without any candidate library names.
pub fn panic_policy(src: &str, items: &[Item], release: bool) -> pon_ir::Cleanup {
    use pon_ir::Cleanup;
    let mut observable = items.iter().any(|item| matches!(&item.sig, Sig::Impl(s)
        if s.methods.iter().any(|name| &**name == "drop")));
    let names = ["BufWriter", "LineWriter", "File", "OpenOptions", "ReadDir", "read_dir", "Child", "Command", "thread", "catch_unwind", "resume_unwind", "panic_any"];
    // None of them can be reached without naming `std`.
    if has_std(src) && names.iter().any(|name| src.contains(name)) {
        let mut thread = false;
        let mut start = false;
        let mut process = false;
        let mut child = false;
        let mut l = lex::Lexer::new(src, false);
        loop {
            l.next();
            if l.tok == lex::T::Eof { break }
            if l.tok != lex::T::Ident { continue }
            match &src[l.start as usize..l.end as usize] {
                "catch_unwind" | "resume_unwind" | "panic_any" => return Cleanup::Threads { release },
                "thread" => thread = true,
                "spawn" | "scope" | "Builder" | "current" | "park" | "park_timeout" | "LocalKey" => start = true,
                "process" => process = true,
                "Child" | "Command" => child = true,
                "BufWriter" | "LineWriter" | "File" | "OpenOptions" | "ReadDir" | "read_dir" => observable = true,
                _ => {}
            }
        }
        if thread && start { return Cleanup::Threads { release } }
        observable |= process && child;
    }
    if observable { Cleanup::Observable { release } } else { Cleanup::Off }
}
