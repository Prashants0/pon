//! Types as they are written, and what they may mention: lifetimes, type parameters and
//! the bounds on those.
use crate::item::{prim, text, unexpected};
use crate::lex::{Lexer, T};
use crate::marks::{self, Group};
use crate::types::{FAULTS, Tv};
use crate::modules::{Is, Modules, SEP, Space, Wrong, NOWHERE};
use crate::{Prim, diag, diag_fix};
use pon_ir::{Diag, Fix};
use std::fmt::Write;
use std::sync::Arc;

/// A type as written, with `Self` replaced by the type it stands for.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum Type {
    Prim(Prim),
    Named(Box<str>),
    /// With arguments.
    Of(Box<Of>),
    /// A type parameter, by number.
    Param(u8),
    /// `<T as Trait>::Name`, or `T::Name`.
    Assoc(Box<(Type, Option<TraitRef>, Box<str>)>),
    /// `impl Trait` as a result: which one of them in the signature.
    Opaque(u8),
    /// The same of a function that is called, with its type parameters.
    Hidden(Box<(pon_ir::SymId, Vec<Type>, u8)>),
    Array(Box<(Type, Len)>),
    Slice(Box<Type>),
    Ref(Lt, Box<Type>),
    RefMut(Lt, Box<Type>),
    Vec(Box<Type>),
    String,
    /// Has no size, so it stands behind a reference.
    Str,
    /// Of one type or more.
    Tuple(Box<[Type]>),
    Option(Box<Type>),
    Result(Box<(Type, Type)>),
    /// One of `types::FAULTS`.
    Fault(u8),
    /// `_`, in the body of a function.
    Open,
    /// A closure, by the number of the function that it is.
    Closure(u32),
    /// `fn(A) -> B`, as the bound `Fn(A) -> B`.
    Pointer(Box<TraitRef>),
    /// `dyn Trait + 'a`. It has no size, so it stands behind a reference or in a `Box`.
    Dyn(Box<(TraitRef, Lt, Vec<Box<str>>, Unsaid)>),
    /// Not a type, but the number given for a parameter that is one.
    Number(Box<Len>),
}
impl Default for Type { fn default() -> Self { Type::Prim(Prim::Unit) } }

/// Does a `dyn` last for ever only because its trait does, as `dyn Any`? It is the same type as one that says so.
#[derive(Clone, Copy, Default, Debug)]
pub struct Unsaid(pub bool);
impl PartialEq for Unsaid { fn eq(&self, _: &Self) -> bool { true } }
impl Eq for Unsaid {}
impl std::hash::Hash for Unsaid { fn hash<H: std::hash::Hasher>(&self, _: &mut H) {} }

/// A declared type with its arguments.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Of { pub name: Box<str>, pub lives: Vec<Lt>, pub args: Vec<Type> }

/// The length of an array type: a number, the text of a constant expression, or a parameter.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum Len { Value(u64), Text(Box<str>), Param(u8), Open }

/// A lifetime: one of these, or a declared one by number.
pub type Lt = u8;
/// Not written, or `'_`.
pub const ANON: Lt = 0;
pub const STATIC: Lt = 1;
/// The first of the declared ones.
pub const FIRST: Lt = 2;
/// That of `dyn Trait` if it does not say it: the one of the reference right before it, or else `'static`. It counts as
/// none that is written.
pub const LINK: Lt = 127;
/// Stands among the auto traits of a `dyn` with `+ '_`.
pub const NEW_LIFE: &str = "'_";
/// The first of those that a bound such as `for<'a> Fn(&'a str) -> &'a str` declares for itself.
pub const BOUND: Lt = 128;

/// A trait with its arguments, and what its associated types must be. `Fn(A, B) -> C` is
/// `Fn<(A, B), Output = C>`.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct TraitRef { pub name: Box<str>, pub lives: Vec<Lt>, pub args: Vec<Type>, pub assoc: Vec<(Box<str>, Type)> }
/// `T: Trait`
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Bound { pub ty: Type, pub of: TraitRef }

/// A list that is nearly always empty, so that it takes little room and time where it stands in much else.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Few<T>(pub Option<Box<Vec<T>>>);
impl<T> Default for Few<T> { fn default() -> Self { Few(None) } }
impl<T> std::ops::Deref for Few<T> { type Target = [T]; fn deref(&self) -> &[T] { self.0.as_ref().map_or(&[], |v| v) } }
impl<T> std::ops::DerefMut for Few<T> { fn deref_mut(&mut self) -> &mut [T] { self.0.as_mut().map_or(&mut [], |v| v) } }
impl<T> Few<T> {
    pub fn is_empty(&self) -> bool { self.0.is_none() }
    pub fn push(&mut self, t: T) { self.0.get_or_insert_default().push(t) }
}
/// What a declaration leaves open for its users to fill in.
#[derive(Clone, PartialEq, Eq, Hash, Debug, Default)]
pub struct Generics {
    /// The names of lifetimes, which have the numbers from `FIRST` on.
    pub lives: Vec<Box<str>>,
    /// The names of type parameters: those of the `impl` or trait first, where `Self` of a trait
    /// is number 0. `impl Trait` as the type of a parameter is one without a name.
    pub types: Vec<Box<str>>,
    /// Those among them that are numbers, as in `const N: usize`, and of which type.
    pub numbers: Vec<(u8, Prim)>,
    pub bounds: Vec<Bound>,
    /// Those that may have no size, like `str`: `T: ?Sized`. Also types that nothing is asked of, as in `where T::Item: {}`.
    pub loose: Vec<Type>,
    /// The first lives at least as long as the second.
    pub outlives: Vec<(Lt, Lt)>,
    /// The same for a type.
    pub lasting: Vec<(Type, Lt)>,
    /// What stands for those that are left out where the type or trait is used, by number.
    pub defaults: Few<(u8, Type)>,
    /// For each `impl Trait` in the result, what is known of it.
    pub opaque: Vec<Vec<TraitRef>>,
    /// A bit for each of those with `use<'a>`: every lifetime in it is the one that `lasting` says.
    pub exact: u32,
    /// The `impl` or trait that a function stands in, whose parameters come first.
    pub around: Option<Arc<Around>>,
}
/// The header of an `impl` block or trait.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Around {
    pub gen_: Generics,
    /// What `Self` is.
    pub this: Type,
    /// The trait that an `impl` is for.
    pub of: Option<TraitRef>,
}
impl Generics {
    /// Is this one of its lifetimes the same one for every call through a value? That is so if it belongs to the `impl`, or
    /// if a bound is about it.
    pub fn is_early(&self, i: usize) -> bool {
        let l = FIRST + i as Lt;
        i < self.around.as_ref().map_or(0, |a| a.gen_.lives.len()) || self.outlives.iter().any(|o| o.0 == l || o.1 == l) || self.lasting.iter().any(|t| t.1 == l)
            || self.bounds.iter().any(|b| b.of.lives.contains(&l) || std::iter::once(&b.ty).chain(b.of.parts()).any(|t| t.lifetimes().contains(&l)))
    }
    pub fn is_empty(&self) -> bool {
        let Generics { lives, types, numbers, bounds, loose, outlives, lasting, defaults, opaque, exact: _, around } = self;
        lives.is_empty() && types.is_empty() && numbers.is_empty() && bounds.is_empty() && loose.is_empty() && outlives.is_empty() && lasting.is_empty() && defaults.is_empty() && opaque.is_empty() && around.is_none()
    }
}

impl Len {
    fn write_as(&self, out: &mut String, params: &[Box<str>], whole: bool) {
        match self {
            Len::Value(n) => { let _ = write!(out, "{n}"); }
            Len::Text(t) if whole => *out += &t.replace("::", SEP.encode_utf8(&mut [0; 4])),
            Len::Text(t) => *out += t,
            Len::Param(i) => match params.get(*i as usize).filter(|n| !n.is_empty()) {
                Some(n) => *out += n,
                None => { let _ = write!(out, "#{i}"); }
            },
            Len::Open => *out += "_",
        }
    }
}

/// The larger ones of what `Type::levels` gives.
pub fn deeper(a: [u32; 2], b: [u32; 2]) -> [u32; 2] { [a[0].max(b[0]), a[1].max(b[1])] }
impl Type {
    /// Go through the type and all that it is made of, but not into bounds.
    pub fn walk(&self, f: &mut impl FnMut(&Type)) { self.walk_if(&mut |t| { f(t); true }) }
    /// The same, but not into those for which `f` gives false.
    pub fn walk_if(&self, f: &mut impl FnMut(&Type) -> bool) {
        if !f(self) { return }
        match self {
            Type::Slice(t) | Type::Ref(_, t) | Type::RefMut(_, t) | Type::Vec(t) | Type::Option(t) => t.walk_if(f),
            Type::Array(a) => a.0.walk_if(f),
            Type::Tuple(parts) => for p in parts { p.walk_if(f) },
            Type::Of(of) => for p in &of.args { p.walk_if(f) },
            Type::Result(both) => { both.0.walk_if(f); both.1.walk_if(f) }
            Type::Assoc(a) => { a.0.walk_if(f); for p in a.1.iter().flat_map(|t| &t.args) { p.walk_if(f) } }
            Type::Pointer(of) => of.parts().for_each(|p| p.walk_if(f)),
            Type::Dyn(of) => of.0.parts().for_each(|p| p.walk_if(f)),
            _ => {}
        }
    }
    /// The lifetimes written in it, or missing.
    pub fn lifetimes(&self) -> Vec<Lt> { self.lifetimes_in(true) }
    /// Leave only those that count for what a result leaves out: they are written, and not in the parentheses of a
    /// function, which has its own.
    pub fn only_said(&self, all: &mut Vec<Lt>) {
        let mut take = |l: Lt| if let Some(i) = all.iter().position(|a| *a == l) { all.remove(i); };
        self.walk_if(&mut |t| {
            if let Type::Dyn(of) = t && of.3.0 { take(of.1) }
            let of = match t { Type::Dyn(of) if of.0.is_call() => &of.0, Type::Pointer(of) => of, _ => return true };
            of.parts().flat_map(Type::lifetimes).filter(|l| *l < BOUND).for_each(&mut take);
            false
        });
    }
    /// `every`: also what only says which associated type is meant.
    pub fn lifetimes_in(&self, every: bool) -> Vec<Lt> {
        let mut all = vec![];
        self.walk_if(&mut |t| {
            match t {
                Type::Ref(l, _) | Type::RefMut(l, _) => all.push(*l),
                Type::Of(of) => all.extend(&of.lives),
                Type::Assoc(a) if every => all.extend(a.1.iter().flat_map(|of| &of.lives)),
                // Those that it declares itself are nobody else's.
                Type::Pointer(of) => all.extend(of.parts().flat_map(Type::lifetimes).filter(|l| *l < BOUND)),
                Type::Dyn(of) => { all.extend(Some(of.1).filter(|l| *l != LINK)); all.extend(&of.0.lives); all.extend(of.0.parts().flat_map(Type::lifetimes).filter(|l| !of.0.is_call() || *l < BOUND)) }
                _ => {}
            }
            !matches!(t, Type::Pointer(_) | Type::Dyn(_)) && (every || !matches!(t, Type::Assoc(_)))
        });
        all
    }
    /// Is there `'static` in it?
    pub fn has_static(&self) -> bool { self.lifetimes().contains(&STATIC) }
    /// Write it so that equal types are equal texts. Of a path, only the last name counts.
    pub fn write(&self, out: &mut String) { self.write_as(out, &[], false) }
    /// The same, but with whole paths, so that `io::Error` is not `fmt::Error`.
    pub fn write_whole(&self, out: &mut String) { self.write_as(out, &[], true) }
    /// Like `write`, using parameter names from `params` when present (for diagnostics).
    pub(crate) fn write_named(&self, out: &mut String, params: &[Box<str>]) { self.write_as(out, params, false) }
    fn write_as(&self, out: &mut String, params: &[Box<str>], whole: bool) {
        let list = |out: &mut String, before: &str, parts: &[Type], after: &str| {
            *out += before;
            for (i, p) in parts.iter().enumerate() { if i > 0 { *out += ", " } p.write_as(out, params, whole) }
            *out += after;
        };
        let life = |l: Lt| if l == ANON { String::new() } else { format!("'{l} ") };
        match self {
            Type::Prim(p) => *out += crate::item::prim_name(*p as Tv),
            Type::Named(n) => write_path(out, n, whole),
            Type::Of(of) => {
                write_path(out, &of.name, whole);
                *out += "<";
                for l in &of.lives { *out += &life(*l) }
                list(out, "", &of.args, ">");
            }
            Type::Param(i) => match params.get(*i as usize).filter(|n| !n.is_empty()) {
                Some(n) => *out += n,
                None => { let _ = write!(out, "#{i}"); }
            },
            Type::Assoc(a) => {
                *out += "<";
                a.0.write_as(out, params, whole);
                if let Some(t) = &a.1 { *out += " as "; t.write_as(out, params, whole) }
                *out += ">.";
                *out += &a.2;
            }
            Type::Opaque(i) => { let _ = write!(out, "impl {i}"); }
            Type::Hidden(h) => { let _ = write!(out, "impl {} of {}", h.2, h.0.0); list(out, "<", &h.1, ">") }
            Type::Array(a) => { *out += "["; a.0.write_as(out, params, whole); *out += "; "; a.1.write_as(out, params, whole); *out += "]" }
            Type::Number(n) => n.write_as(out, params, whole),
            Type::Slice(t) => list(out, "[", std::slice::from_ref(t), "]"),
            Type::Ref(l, t) => list(out, &format!("&{}", life(*l)), std::slice::from_ref(t), ""),
            Type::RefMut(l, t) => list(out, &format!("&{}mut ", life(*l)), std::slice::from_ref(t), ""),
            Type::Vec(t) => list(out, "Vec<", std::slice::from_ref(t), ">"),
            Type::Option(t) => list(out, "Option<", std::slice::from_ref(t), ">"),
            Type::Result(b) => { *out += "Result<"; b.0.write_as(out, params, whole); list(out, ", ", std::slice::from_ref(&b.1), ">") }
            Type::Tuple(parts) => list(out, "(", parts, if parts.len() == 1 { ",)" } else { ")" }),
            Type::String => *out += "String",
            Type::Str => *out += "str",
            Type::Fault(i) => write_path(out, FAULTS[*i as usize], whole),
            Type::Open => *out += "_",
            Type::Closure(i) => { let _ = write!(out, "closure {i}"); }
            Type::Pointer(of) => { *out += "fn "; list(out, "", &of.args, " -> "); of.assoc.iter().for_each(|a| a.1.write_as(out, params, whole)) }
            Type::Dyn(of) => { *out += "dyn "; for l in of.0.lives.iter().chain([&of.1]) { *out += &life(*l) } of.0.write_as(out, params, whole); for name in &of.2 { *out += " + "; *out += name; } for (n, t) in &of.0.assoc { *out += ", "; *out += n; *out += " = "; t.write_as(out, params, whole) } }
        }
    }
    /// Can `as` make this of something? It may turn into a pointer to a function, a `dyn Trait` or a slice.
    pub fn is_cast(&self) -> bool {
        let object = |t: &Type| matches!(t, Type::Of(of) if last(&of.name) == "RefCell" && matches!(of.args[..], [Type::Dyn(_)]));
        let loose = |t: &Type| matches!(t, Type::Dyn(_) | Type::Slice(_) | Type::Str) || object(t);
        match self { Type::Pointer(_) | Type::Ref(..) | Type::RefMut(..) => true, Type::Of(of) => matches!(&*of.name, "::RawMut" | "::RawConst") || matches!(&of.args[..], [t] if loose(t)) && matches!(last(&of.name), "Box" | "Rc" | "Arc" | "Weak" | "ArcWeak"), _ => false }
    }
    /// Of how many types is it made?
    pub fn nodes(&self) -> usize { let mut n = 0; self.walk(&mut |_| n += 1); n }
    /// How many types stand in each other in it, and how many closures? `made` says the latter of a closure.
    pub fn levels(&self, made: &impl Fn(pon_ir::SymId) -> u32) -> [u32; 2] {
        if let Type::Closure(i) = self { return [made(pon_ir::SymId(*i)); 2] }
        let mut most = [0; 2];
        self.walk_if(&mut |t| std::ptr::eq(t, self) || { most = deeper(most, t.levels(made)); false });
        [most[0] + 1, most[1]]
    }
    /// How many parts of it are left open?
    pub fn open(&self) -> usize { let mut n = 0; self.walk(&mut |t| n += (*t == Type::Open || matches!(t, Type::Array(a) if a.1 == Len::Open)) as usize); n }
    pub fn names_param(&self) -> bool { let mut any = false; self.walk(&mut |t| any |= matches!(t, Type::Param(_))); any }
    /// Is it `&'static str`?
    pub fn is_literal(&self) -> bool { matches!(self, Type::Ref(STATIC, t) if **t == Type::Str) }
    /// Could it have lifetimes that are not written? Only the declaration of a named one tells.
    pub fn may_hide(&self) -> bool { let mut any = false; self.walk(&mut |t| any |= matches!(t, Type::Named(_)) || matches!(t, Type::Of(o) if o.lives.is_empty()) || matches!(t, Type::Dyn(o) if o.0.lives.is_empty() && !o.0.is_call())); any }
}

/// A path as it is written in types, without spaces.
pub fn path(s: &[u8]) -> Box<str> { shown(s).chars().filter(|c| !c.is_whitespace() && !c.is_ascii_control()).collect::<String>().into() }
/// Write a path or only its last name. In the name of an item, `::` stands before its own name, and `SEP` between modules.
fn write_path(out: &mut String, path: &str, whole: bool) {
    if !whole { return *out += last(path) }
    for (i, part) in path.split("::").enumerate() { if i > 0 { out.push(SEP) } *out += part }
}
/// The last name of a path.
pub fn last(path: &str) -> &str { path.rfind("::").map_or(path, |i| &path[i + 2..]) }
impl TraitRef {
    /// The types in it: the arguments and those that associated ones must be.
    pub fn parts(&self) -> impl Iterator<Item = &Type> { self.args.iter().chain(self.assoc.iter().map(|a| &a.1)) }
    /// Is it `Fn(..)` or the like?
    pub fn is_call(&self) -> bool { matches!(last(&self.name), "Fn" | "FnMut" | "FnOnce") }
    pub fn write_whole(&self, out: &mut String) { self.write_as(out, &[], true) }
    fn write_as(&self, out: &mut String, params: &[Box<str>], whole: bool) {
        write_path(out, &self.name, whole);
        if self.args.is_empty() { return }
        *out += "<";
        for (i, a) in self.args.iter().enumerate() { if i > 0 { *out += ", " } a.write_as(out, params, whole) }
        *out += ">";
    }
}

/// The type parameters and lifetimes of an `impl` that its header does not settle. `assoc`: the types
/// in it, where such a lifetime does harm.
pub fn unsettled<'g>(g: &'g Generics, this: &Type, of: Option<&TraitRef>, assoc: &[&Type]) -> Vec<&'g str> {
    let (mut types, mut lives) = (0, 0);
    settles(this, &mut types, &mut lives);
    if let Some(of) = of {
        for a in &of.args { settles(a, &mut types, &mut lives) }
        for l in &of.lives { settles(&Type::Ref(*l, Box::default()), &mut types, &mut lives) }
    }
    follow(g, &mut types, &mut lives);
    let mut used = 0u64;
    for t in assoc { t.walk(&mut |t| match t { Type::Ref(l, _) | Type::RefMut(l, _) if *l >= FIRST => used |= 1 << (l - FIRST).min(63), Type::Of(o) => for l in &o.lives { if *l >= FIRST { used |= 1 << (l - FIRST).min(63) } }, Type::Dyn(o) => for l in o.0.lives.iter().chain([&o.1]) { if (FIRST..LINK).contains(l) { used |= 1 << (l - FIRST).min(63) } }, _ => {} }) }
    let missing = |all: u64, i: usize| all >> i.min(63) & 1 == 0;
    let types = g.types.iter().enumerate().filter(move |t| missing(types, t.0)).map(|t| &**t.1);
    types.chain(g.lives.iter().enumerate().filter(|l| missing(lives, l.0) && !missing(used, l.0)).map(|l| &**l.1)).collect()
}
/// What a type says of the parameters: which types and lifetimes are known if it is.
fn settles(t: &Type, types: &mut u64, lives: &mut u64) {
    let mut life = |l: Lt| if (FIRST..LINK).contains(&l) { *lives |= 1 << (l - FIRST).min(63) };
    match t {
        Type::Number(n) => if let Len::Param(i) = **n { *types |= 1 << i },
        // What a type follows from is not known by it.
        Type::Assoc(_) => {}
        Type::Param(i) => *types |= 1 << i,
        Type::Ref(l, t) | Type::RefMut(l, t) => { life(*l); settles(t, types, lives) }
        Type::Slice(t) | Type::Vec(t) | Type::Option(t) => settles(t, types, lives),
        Type::Array(a) => { settles(&a.0, types, lives); if let Len::Param(i) = a.1 { *types |= 1 << i } }
        Type::Tuple(parts) => for p in parts { settles(p, types, lives) },
        Type::Result(b) => { settles(&b.0, types, lives); settles(&b.1, types, lives) }
        Type::Of(o) => { for l in &o.lives { life(*l) } for a in &o.args { settles(a, types, lives) } }
        Type::Dyn(of) => { life(of.1); for l in &of.0.lives { life(*l) } for a in of.0.parts() { settles(a, types, lives) } }
        Type::Pointer(of) => for a in of.parts() { settles(a, types, lives) },
        _ => {}
    }
}
/// `F: Fn(A) -> B` settles `B` once `F` and `A` are. The same for each bound in `g`.
pub fn follow(g: &Generics, types: &mut u64, lives: &mut u64) {
    let mut before = !*types;
    while before != *types {
        before = *types;
        for b in &g.bounds {
            let mut from = 0;
            for t in [&b.ty].into_iter().chain(&b.of.args) { t.walk(&mut |t| if let Type::Param(i) = t { from |= 1u64 << i }) }
            if from & !*types == 0 { for (_, t) in &b.of.assoc { settles(t, types, lives) } }
        }
    }
}

/// Of how many of these lifetimes, those of one parameter, could one that is left out be the same?
pub fn sources(of: &[Lt]) -> usize { of.iter().enumerate().filter(|(i, l)| **l == ANON || !of[..*i].contains(l)).count() }

/// What the names in a type mean where it stands.
#[derive(Clone, Default)]
pub struct Scope<'a> {
    /// The type of the `impl` block around it, and with its arguments.
    pub owner: Option<&'a str>,
    pub this: Option<Type>,
    pub of: Option<TraitRef>,
    pub gen_: Generics,
    /// Lifetimes that the bound around it declares, by hash.
    pub bound: Vec<Box<str>>,
    /// Inside of the brackets of `Fn(..)`, where every reference has a lifetime of its own.
    pub fresh: bool,
    /// A function signature has item defaults for object lifetimes even in a body.
    pub signature: bool,
    /// A lifetime must be written here.
    pub strict: bool,
    /// `impl Trait` may stand here: 1 as the type of a parameter, 2 as that of a result.
    pub hidden: u8,
    /// Where lifetimes can be declared.
    pub declare: u32,
    /// Does it stand behind a reference?
    pub link: Link,
    /// In the header of an `impl`, where each that is not written is one more parameter.
    pub counted: bool,
    /// Names that `use` brings into the blocks around, and their paths.
    pub known: Vec<(Box<str>, Box<str>)>,
    /// The modules of the file, and the one that this stands in.
    pub mods: Option<(&'a Modules, u16)>,
    /// Something like `T::Name<'a>` or `<T as Trait<'a>>::Name` was read, which may be another type for each lifetime.
    pub lasts: bool,
    /// What stands in `use<..>`.
    pub uses: Vec<Uses>,
}
/// The lifetimes and a bit for each type in the `use<..>` of the `impl Trait` with number `of`.
#[derive(Clone)]
pub struct Uses { pub of: u8, pub lives: Vec<Lt>, pub types: u64, pub at: (u32, u32) }

/// Is it the `super` in `super::super::name`?
pub fn goes_up(lx: &Lexer, before: &str) -> bool { lx.tok == T::Up && text(lx) == b"super" && (before == "self" || before.ends_with("super")) }

fn last_of(name: &str) -> &str { last(name) }
/// A constant expression that can be read in any module: its names begin with `crate`. Or a name that means nothing
/// here, and why, as `modules::explain` knows it. `this`: what `Self` is.
fn absolute(s: &str, (mods, home): (&Modules, u16), this: Option<&str>, at: (u32, u32)) -> Result<String, (&'static str, String)> {
    let (mut lx, mut out, mut done) = (Lexer::new(s, false), String::new(), 0);
    lx.next();
    // `last`: the item that the last path leads to, of which something may follow as in `<Name>::LEN` or `Name::<i32>::LEN`.
    // `open`: the brackets around, with what stood before a `<`, and whether types stand in them.
    let (mut before, mut last, mut open) = (T::Eof, None::<std::sync::Arc<str>>, Vec::<(T, Option<std::sync::Arc<str>>, bool)>::new());
    // Is the last name that of a type? Does a type follow after the next `:`?
    let (mut typed, mut declares) = (false, false);
    // Where this is read, the names of the root are known, which a module does not have.
    let astray = |first: &str| !matches!(first, "crate" | "self" | "super") && mods.module(home) != 0 && [Space::Value, Space::Type].iter().any(|&s| !matches!(mods.find(NOWHERE, first, s), Err(Wrong::Unknown)));
    let hides = |is: &str| if mods.asks(home, is, at) { Ok(()) } else if mods.hides(home, is) { Err(("?private", last_of(is).into())) } else { Ok(()) };
    while !matches!(lx.tok, T::Eof | T::Bad) {
        let (start, tok, word) = (lx.start as usize, lx.tok, text(&lx));
        let types = open.last().is_some_and(|o| o.2);
        // After a value, `<` compares it. `T::Colon`: a type comes next.
        let compares = matches!(tok, T::Lt | T::Shl) && !types && !typed && matches!(before, T::Ident | T::Up | T::SelfValue | T::Int | T::Float | T::Char | T::Str | T::True | T::False | T::RParen | T::RBracket | T::RBrace);
        let now = if word == b"as" { T::Colon } else if compares || tok == T::Colon && !declares { T::Le } else { tok };
        let ahead = std::mem::replace(&mut before, now);
        if compares { last = None; lx.next(); continue }
        lx.next();
        match tok {
            T::Lt | T::Shl => { typed = false; for _ in 0..1 + (tok == T::Shl) as u8 { open.push((T::Lt, last.take(), true)) } }
            // Elsewhere it compares.
            T::Gt | T::Shr if open.last().is_some_and(|o| o.0 == T::Lt) => for _ in 0..1 + (tok == T::Shr) as u8 { if let Some(o) = open.pop_if(|o| o.0 == T::Lt) { last = o.1.or(last) } },
            T::LBrace | T::LParen | T::LBracket => { open.push((tok, None, tok != T::LBrace && (types || ahead == T::Colon))); (last, typed) = (None, false) }
            T::RBrace | T::RParen | T::RBracket => { while open.pop().is_some_and(|o| o.0 == T::Lt) {} (last, typed) = (None, false) }
            // The length in `[u8; N]`.
            T::Semi => { if let Some(o) = open.last_mut() { o.2 = false } (last, typed, declares) = (None, false, false) }
            T::PathSep => {}
            // Its name is put there later.
            T::SelfType => (last, typed) = (this.map(Into::into), true),
            T::Ident if ahead == T::PathSep => { if let Some(of) = &last { hides(&format!("{of}::{}", shown(word)))? } (last, typed) = (None, false) }
            T::Ident | T::Up | T::SelfValue if ahead != T::Dot => {
                let mut end = lx.prev_end as usize;
                while lx.tok == T::PathSep {
                    let mut more = lx.clone();
                    more.next();
                    if !matches!(more.tok, T::Ident | T::Up) { break }
                    end = more.end as usize;
                    more.next();
                    lx = more;
                }
                let name = path(&s.as_bytes()[start..end]);
                // Nearly all of them are values, but there can be types in it too, as in `N as usize` or `size_of::<T>()`.
                typed = types || ahead == T::Colon;
                let spaces = if typed { [Space::Type, Space::Value] } else { [Space::Value, Space::Type] };
                // A name can be both, one of them private, and where this is read nothing is. Only one that is nothing here is the other.
                let is = match (mods.find(home, &name, spaces[0]), lx.tok) {
                    (Err(e @ (Wrong::Unknown | Wrong::Later)), after) => match mods.find(home, &name, spaces[1]) {
                        // Under its whole name there may be one of the first kind too, which only that module has. It would be taken there.
                        Ok(Is::Item(is)) if after != T::LBrace && !is.starts_with("std::") && !matches!(mods.find(NOWHERE, &mods.everywhere(&is), spaces[0]), Err(Wrong::Unknown)) => return Err(("", name.into())),
                        is => is.map_err(|_| e),
                    },
                    // `Name { .. }` can be a value of the type, or a block after a value.
                    (Ok(_), T::LBrace) if let Err(e @ (Wrong::Private(_) | Wrong::Vague(_))) = mods.find(home, &name, spaces[1]) => Err(e),
                    (is, _) => is,
                };
                last = match is {
                    Err(Wrong::Private(n)) => return Err(("?private", n)),
                    Err(Wrong::Vague(n)) => return Err(("?vague", n)),
                    Ok(Is::Item(is)) => { hides(&is)?; Some(is) }
                    Ok(Is::Module(_)) => None,
                    Err(Wrong::Unknown | Wrong::Later) => {
                        let first = crate::names::cut(&name).map_or(&*name, |p| p.0);
                        // These say themselves that it is a module, in which there is nothing of this name.
                        if mods.module(home) != 0 && matches!(first, "self" | "super") { return Err(("", name.into())) }
                        if !astray(first) || crate::modules::is_built_in(first) { None }
                        else if let Some(whole) = crate::names::everywhere(first) { Some(format!("{whole}{}", &name[first.len()..]).into()) }
                        else { return Err(("", first.into())) }
                    }
                };
                out += &s[done..start];
                done = end;
                // The parts of a name stay in the table under what they are written as.
                out += &match &last { Some(is) if !is.starts_with("std::") => mods.everywhere(is), Some(is) if name.split("::").next().is_some_and(astray) => is.to_string(), _ => s[start..end].to_string() };
            }
            _ => { declares = tok == T::Let || declares && tok != T::Eq; (last, typed) = (None, false) }
        }
    }
    Ok(out + &s[done..])
}

/// Where a type stands: right behind a reference, or in parentheses there, or elsewhere.
#[derive(Clone, Copy, PartialEq, Default)]
pub enum Link { #[default] No, Near, Apart }

use crate::MAX_LEVELS as MAX_NEST;

fn shown(s: &[u8]) -> std::borrow::Cow<'_, str> { String::from_utf8_lossy(s) }

impl Scope<'_> {
    /// What the names in an `impl` block mean.
    pub fn inside<'a>(owner: Option<&'a str>, around: Option<&Around>) -> Scope<'a> {
        let mut gen_ = around.map_or_else(Generics::default, |a| a.gen_.clone());
        // These are of the trait, not of what stands in it.
        gen_.defaults = Few(None);
        Scope { owner, this: around.map(|a| a.this.clone()), of: around.and_then(|a| a.of.clone()), gen_, ..Scope::default() }
    }
    /// The whole name of a type or trait, from what is written.
    pub fn real(&self, name: Box<str>) -> Box<str> {
        match self.mods {
            Some((m, home)) => m.real(home, &name, Space::Type).into(),
            None if name.starts_with("crate::") || name.starts_with("self::") => name[name.find("::").map_or(0, |i| i + 2)..].into(),
            None => name,
        }
    }
    /// Is this path, which ends in `Result`, one of the program? One of its root has the same short name as that of the library.
    #[inline]
    pub fn has_own_result(&self, path: &str) -> bool { path.ends_with("Result") && self.mods.is_some_and(|(m, home)| matches!(m.find(home, path, Space::Type), Ok(Is::Item(of)) if *of == *"Result")) }
    /// The same for a type, of which those that the compiler knows have a short name.
    pub fn type_name(&self, name: Box<str>) -> Box<str> {
        let name = self.real(name);
        if !(name.starts_with("std::") || name.starts_with("core::")) { return name }
        let rest = name.split_once("::").map_or("", |n| n.1);
        if name.starts_with("core") && !crate::names::in_core(rest) { return name }
        let whole = format!("std::{rest}");
        let short = crate::names::plain(&whole);
        if short.len() < whole.len() { short.into() } else { name }
    }
    pub fn self_type(&self) -> Option<Type> {
        let mut t = self.this.clone().or_else(|| self.owner.map(|o| Type::Named(o.into())))?;
        // In `impl .. for dyn T`, the default was fixed before borrowing Self.
        if let Type::Dyn(of) = &mut t && of.1 == LINK { of.1 = STATIC }
        Some(t)
    }

    /// An array length or another number in a type. It may be read anywhere, so `Self` gets its name here.
    fn number(&self, s: &[u8], at: (u32, u32), diags: &mut Vec<Diag>) -> Len {
        if let Some(i) = self.gen_.number(s) { return Len::Param(i) }
        let mut text = shown(s);
        if let Some(m) = self.mods {
            let this = self.self_type();
            match absolute(&text, m, this.as_ref().and_then(crate::modules::name_in), at) {
                Ok(o) => text = o.into(),
                // It may be a variable in there.
                Err(("", n)) if text.contains("let ") || text.contains('|') => diags.push(diag("unsupported", at.0, at.1, format!("`{n}` is also a name at the root of the file; give the variable in this length another one"))),
                Err(("", n)) if let Some(m) = crate::rust_names::lacking(&n) => diags.push(diag("unsupported", at.0, at.1, m.into())),
                Err(("", n)) => diags.push(diag("unknown-name", at.0, at.1, format!("there is no `{n}` here"))),
                Err((why, n)) => diags.push(diag("unknown-name", at.0, at.1, format!("{why}{SEP}{n}"))),
            }
        }
        let mut out = String::new();
        let (mut done, inside) = (0, |c: Option<char>| c.is_some_and(|c| c == '_' || c.is_alphanumeric()));
        if let Some(owner) = self.owner { for (i, me) in text.match_indices("Self") {
            if inside(text[..i].chars().next_back()) || inside(text[i + me.len()..].chars().next()) { continue }
            out += &text[done..i];
            out += &match self.mods { Some((m, _)) => m.everywhere(owner), None => owner.into() };
            done = i + me.len();
        } }
        out += &text[done..];
        Len::Text(out.into())
    }

    /// The lifetime that is the current token.
    pub fn life(&mut self, lx: &Lexer, diags: &mut Vec<Diag>) -> Lt {
        let name = text(lx);
        if name == b"'_" { return self.reference(lx, diags) }
        if name == b"'static" { return STATIC }
        let find = |list: &[Box<str>], from: Lt| list.iter().position(|l| l.as_bytes() == name).map(|i| from + i as Lt);
        if let Some(l) = find(&self.bound, BOUND).or(find(&self.gen_.lives, FIRST)) { return l }
        let name = shown(name);
        let fix = (self.declare != 0 && self.gen_.lives.is_empty() && self.gen_.types.is_empty())
            .then(|| Fix { description: "declare it".into(), start: self.declare, end: self.declare, replacement: format!("<{name}>") });
        diags.push(diag_fix("unknown-lifetime", lx.start, lx.end, format!("lifetime `{name}` is not declared; declare it after the name, as in `<{name}>`"), fix));
        ANON
    }
    /// One that is not written.
    fn anonymous(&mut self, lx: &Lexer, diags: &mut Vec<Diag>) -> Lt {
        if self.counted {
            self.gen_.lives.push("".into());
            return FIRST + self.gen_.lives.len() as Lt - 1;
        }
        if self.strict {
            let m = "a reference needs a lifetime here, which must be declared, as in `struct Name<'a> { text: &'a str }` or `fn f<'a>(all: impl Iterator<Item = &'a str>)`; or own the value, as a `String` or `Vec` does";
            diags.push(diag("missing-lifetime", lx.start, lx.end, m.into()));
        }
        ANON
    }
}

/// Pass over the `::` of `::std::..`. No other name can begin with `std` or `core`, so it says nothing. All others that begin with
/// `::` are of other packages. Alone, `::std` is nothing that has a value or a type, and no new name either.
#[cold]
pub fn from_root(lx: &mut Lexer) {
    let mut next = lx.clone();
    next.next();
    if next.tok != T::Ident || !matches!(text(&next), b"std" | b"core") { return }
    let path = next.clone();
    next.next();
    if next.tok == T::PathSep { *lx = path }
}
/// A type. Unsupported ones are reported, skipped, and give None.
/// `generic`: a `<` after the name belongs to the type.
pub fn ty(lx: &mut Lexer, diags: &mut Vec<Diag>, generic: bool, scope: &mut Scope, nest: u32) -> Option<Type> {
    let (start, end) = (lx.start, lx.end);
    if nest > MAX_NEST {
        diags.push(diag("too-deep", start, end, "this type is nested too deeply".into()));
        skip_type(lx);
        return None;
    }
    let link = std::mem::take(&mut scope.link);
    if lx.tok == T::PathSep { from_root(lx) }
    let what = match lx.tok {
        T::Ident | T::Up | T::SelfValue => return named(lx, diags, generic, scope, nest),
        T::SelfType => {
            lx.next();
            let this = scope.self_type();
            if this.is_none() { diags.push(diag("unknown-type", start, end, "`Self` is only allowed inside `impl`".into())) }
            return if lx.tok == T::PathSep { let of = scope.of.as_ref().map(TraitRef::or_above); associated(lx, diags, scope, generic, this?, of) } else { this };
        }
        T::Underscore if lx.open => { lx.next(); return Some(Type::Open) }
        T::LParen => {
            lx.next();
            if lx.tok == T::RParen { lx.next(); return Some(Type::Prim(Prim::Unit)) }
            let (mut parts, mut commas) = (vec![], 0);
            if link != Link::No { scope.link = Link::Apart }
            loop {
                parts.push(ty(lx, diags, true, scope, nest + 1)?);
                if lx.tok == T::Comma { lx.next(); commas += 1 } else if lx.tok != T::RParen { diags.push(unexpected(lx, "`,` or `)`")); return None }
                if lx.tok == T::RParen { break }
            }
            lx.next();
            // `(i32)` is only an `i32`.
            if commas == 0 { return parts.pop() }
            return Some(Type::Tuple(parts.into()));
        }
        T::And | T::AndAnd => {
            // `&&T` is a reference to a reference.
            let twice = lx.tok == T::AndAnd;
            let outer = if twice { scope.reference(lx, diags) } else { ANON };
            lx.next();
            let l = if lx.tok == T::Lifetime { let l = scope.life(lx, diags); lx.next(); l } else {
                let at = (lx.start, lx.end);
                (lx.start, lx.end) = (start, end);
                let l = scope.reference(lx, diags);
                (lx.start, lx.end) = at;
                l
            };
            let mutable = lx.tok == T::Mut;
            if mutable { lx.next() }
            scope.link = Link::Near;
            let simple = lx.tok != T::LParen;
            let inner = Box::new(ty(lx, diags, generic, scope, nest + 1)?);
            if simple && let Type::Dyn(_) = *inner && lx.tok == T::Plus { diags.push(diag("syntax", lx.start, lx.end, "write `&(dyn Trait + ..)`, with parentheses, to say more than one thing of it".into())); return None }
            let t = if mutable { Type::RefMut(l, inner) } else { Type::Ref(l, inner) };
            return Some(if twice { Type::Ref(outer, Box::new(t)) } else { t });
        }
        T::LBracket => return list(lx, diags, scope, nest),
        T::Lt | T::Shl => {
            // `<T as Trait>::Name`
            lx.at_angle();
            lx.next();
            let t = ty(lx, diags, true, scope, nest + 1)?;
            let of = if lx.tok == T::As { lx.next(); Some(trait_ref(lx, diags, scope, nest + 1)?) } else { None };
            if !lx.close_angle() { diags.push(unexpected(lx, "`>`")); return None }
            if lx.tok != T::PathSep { diags.push(unexpected(lx, "`::`")); return None }
            return associated(lx, diags, scope, generic, t, of);
        }
        T::Impl if matches!(scope.hidden, 1 | 2) => {
            lx.next();
            let mut list = vec![];
            let kind = std::mem::replace(&mut scope.hidden, 3);
            let of = if kind == 2 { Type::Opaque(scope.gen_.opaque.len() as u8) } else { Type::Param(scope.gen_.types.len() as u8) };
            let strict = scope.strict;
            scope.strict |= kind == 1;
            let fine = bounds(lx, diags, scope, nest + 1, &mut list, Some(&of));
            scope.strict = strict;
            fine?;
            scope.hidden = kind;
            if kind == 2 {
                scope.gen_.opaque.push(list);
                return Some(Type::Opaque(scope.gen_.opaque.len() as u8 - 1));
            }
            let i = scope.gen_.types.len() as u8;
            scope.gen_.types.push("".into());
            scope.gen_.bounds.extend(list.into_iter().map(|of| Bound { ty: Type::Param(i), of }));
            return Some(Type::Param(i));
        }
        T::Fn | T::For => {
            let mark = scope.bound.len();
            if lx.tok == T::For { declared_lives(lx, diags, scope)?; }
            if lx.tok != T::Fn { diags.push(unexpected(lx, "`fn`")); return None }
            lx.next();
            if lx.tok != T::LParen { diags.push(unexpected(lx, "`(`")); return None }
            let of = called(lx, diags, scope, nest, "Fn".into(), true)?;
            scope.bound.truncate(mark);
            return Some(Type::Pointer(Box::new(of)));
        }
        T::Impl => "`impl Trait` is only supported as the type of a parameter or result; use a concrete type, a type parameter `<T: Trait>`, or `Box<dyn Trait>` instead",
        T::Star => {
            lx.next();
            let name = match lx.tok {
                T::Const => "::RawConst", T::Mut => "::RawMut",
                _ => { diags.push(unexpected(lx, "`const` or `mut`")); return None }
            };
            lx.next();
            let elem = ty(lx, diags, generic, scope, nest + 1)?;
            return Some(Type::Of(Box::new(Of { name: name.into(), lives: vec![], args: vec![elem] })));
        }
        T::Not => "the type `!` is only supported as the result of a function, as in `fn stop() -> !`; elsewhere use `()` or the expected type, or `std::convert::Infallible` in `Result`",
        T::Underscore => "the type `_` is not supported; leave the type out",
        T::Open => return group(lx, diags, scope, nest, link),
        T::OtherKw if text(lx) == b"dyn" => return object(lx, diags, scope, nest, link),
        T::OtherKw | T::ItemKw if text(lx) == b"extern" => "`extern` is not supported; Pon has no FFI or C ABI, so there is no replacement",
        T::OtherKw | T::ItemKw if text(lx) == b"unsafe" => "`unsafe` is only supported for blocks",
        T::OtherKw | T::ItemKw => "this kind of type is not supported",
        _ => { diags.push(unexpected(lx, "a type")); return None }
    };
    lx.next();
    skip_type(lx);
    diags.push(diag("unsupported", start, lx.prev_end.max(end), what.into()));
    None
}

/// A type that a macro got or gives, from its `Open`.
#[cold]
fn group(lx: &mut Lexer, diags: &mut Vec<Diag>, scope: &mut Scope, nest: u32, link: Link) -> Option<Type> {
    let kind = marks::group(text(lx));
    if !matches!(kind, Group::Type | Group::Path | Group::Call | Group::Calls | Group::Braces) { diags.push(unexpected(lx, "a type")); return None }
    lx.next();
    if link != Link::No { scope.link = Link::Apart }
    let t = ty(lx, diags, true, scope, nest + 1)?;
    group_ends(lx, diags)?;
    Some(t)
}
/// The end of a group with a type or path, which does not go on after it.
fn group_ends(lx: &mut Lexer, diags: &mut Vec<Diag>) -> Option<()> {
    if lx.tok != T::Close { diags.push(unexpected(lx, "the end of what the macro puts here")); return None }
    lx.next();
    if lx.tok == T::PathSep { diags.push(unexpected(lx, "the end of the type; what comes from a macro cannot go on, but `<$t>::Name` can")); return None }
    Some(())
}

/// `dyn Trait + 'a`, with `dyn` as the current token.
fn object(lx: &mut Lexer, diags: &mut Vec<Diag>, scope: &mut Scope, nest: u32, link: Link) -> Option<Type> {
    let start = lx.start;
    let (mut found, mut life, mut markers) = (None, None, vec![]);
    loop {
        lx.next();
        if lx.tok == T::Lifetime {
            let l = scope.life(lx, diags);
            // In the parameter of a closure this is not the same as nothing.
            if l == ANON { markers.push(NEW_LIFE.into()) }
            if life.replace(l).is_some() { diags.push(diag("syntax", lx.start, lx.end, "a `dyn Trait` has only one lifetime".into())); return None }
            lx.next();
        } else {
            let (at, mark, group) = ((lx.start, lx.end), scope.bound.len(), lx.tok == T::LParen);
            if group { lx.next() }
            if lx.tok == T::For { declared_lives(lx, diags, scope)?; }
            let own = mark..scope.bound.len();
            if lx.tok == T::PathSep { from_root(lx) }
            if !matches!(lx.tok, T::Ident | T::Up | T::SelfValue | T::Open) { diags.push(unexpected(lx, "the name of a trait")); return None }
            let of = trait_ref(lx, diags, scope, nest + 1)?;
            // Those of an `Fn` around it stay.
            if scope.bound.len() == own.end { scope.bound.truncate(mark) } else { for l in &mut scope.bound[own.clone()] { *l = "".into() } }
            if !of.is_call() && of.lives.iter().copied().chain(of.parts().flat_map(Type::lifetimes)).any(|l| l >= BOUND && own.contains(&((l - BOUND) as usize))) {
                diags.push(diag("unsupported", at.0, at.1, "in a `dyn`, `for<'a>` is only supported for `Fn` and the like; give the trait a function with a lifetime of its own".into()));
                return None;
            }
            if group { if lx.tok != T::RParen { diags.push(unexpected(lx, "`)`")); return None } lx.next() }
            if last(&of.name) == "Unpin" {
                diags.push(diag("unsupported", at.0, at.1, "`Unpin` is not supported; Pon has no `Pin`, so leave `Unpin` out".into()));
                return None;
            }
            // Resolve names later. An import may rename an auto trait, and
            // the file may declare a trait of its own called Send.
            if let Some(first) = &mut found {
                let first: &mut TraitRef = first;
                let mut extra = of;
                if matches!(last(&first.name), "Send" | "Sync") || !extra.args.is_empty() || !extra.assoc.is_empty() {
                    std::mem::swap(first, &mut extra);
                }
                if !extra.args.is_empty() || !extra.assoc.is_empty() || !extra.lives.is_empty() {
                    diags.push(diag("wrong-count", at.0, at.1, "a `dyn` can only have one non-auto trait".into()));
                    return None;
                }
                markers.push(extra.name);
            } else { found = Some(of) }
        }
        if lx.tok != T::Plus || link == Link::Near { break }
    }
    let Some(of) = found else { diags.push(diag("syntax", start, lx.prev_end, "`dyn` needs the name of a trait".into())); return None };
    // `Any` is for what lasts for ever, so in Rust its `dyn` does if nothing else is written.
    let unsaid = Unsaid(last(&of.name) == "Any" && life.is_none());
    if unsaid.0 { life = Some(STATIC) }
    // In a body the compiler finds out how long what is in a `Box` lasts.
    Some(Type::Dyn(Box::new((of, life.unwrap_or(if link == Link::No && lx.open && !scope.signature { ANON } else { LINK }), markers, unsaid))))
}

impl Scope<'_> {
    /// The lifetime of a reference that does not say it.
    fn reference(&mut self, lx: &Lexer, diags: &mut Vec<Diag>) -> Lt {
        if !self.fresh { return self.anonymous(lx, diags) }
        self.bound.push("".into());
        BOUND + self.bound.len() as Lt - 1
    }
}

/// `::Name` after a type.
fn associated(lx: &mut Lexer, diags: &mut Vec<Diag>, scope: &mut Scope, generic: bool, t: Type, mut of: Option<TraitRef>) -> Option<Type> {
    lx.next();
    if lx.tok != T::Ident { diags.push(unexpected(lx, "the name of an associated type")); return None }
    let name = shown(text(lx)).into();
    lx.next();
    if generic && lx.at_angle() { of = Some(crate::families::written(of, own_lives(lx, diags, scope)?)) }
    scope.lasts |= of.as_ref().is_some_and(|of| !of.lives.is_empty());
    let t = Type::Assoc(Box::new((t, of, name)));
    if lx.tok == T::PathSep {
        // Rust looks for a name only in the trait around, or in what the bounds of a parameter say.
        lx.next();
        let name = if lx.tok == T::Ident { shown(text(lx)) } else { "Name".into() };
        diags.push(diag("ambiguous-type", lx.start, lx.end, format!("Rust wants to know here which trait has the type `{name}`; write it, as in `<Type as Trait>::{name}`")));
        return None;
    }
    Some(t)
}

/// The lifetimes of `T::Name<'a>`, from the `<`.
#[cold]
fn own_lives(lx: &mut Lexer, diags: &mut Vec<Diag>, scope: &mut Scope) -> Option<Vec<Lt>> {
    scope.lasts = true;
    lx.next();
    let mut lives = vec![];
    while !lx.close_angle() {
        if lx.tok != T::Lifetime { diags.push(diag("unsupported", lx.start, lx.end, "an associated type can only have lifetimes here; types are not supported".into())); return None }
        lives.push(scope.life(lx, diags));
        lx.next();
        if lx.tok == T::Comma { lx.next() } else if !matches!(lx.tok, T::Gt | T::Shr | T::Ge | T::ShrEq) { diags.push(unexpected(lx, "`,` or `>`")); return None }
    }
    Some(lives)
}
/// A name, perhaps with a path before it, and its arguments.
fn named(lx: &mut Lexer, diags: &mut Vec<Diag>, generic: bool, scope: &mut Scope, nest: u32) -> Option<Type> {
    let (start, end) = (lx.start, lx.end);
    let s = text(lx);
    lx.next();
    if scope.known.is_empty() && scope.gen_.types.is_empty() && lx.tok != T::PathSep && lx.tok != T::Lt && let Some(p) = prim(s) { return Some(Type::Prim(p)) }
    let known = scope.known.iter().rev().find(|k| k.0.as_bytes() == s).map(|k| k.1.clone());
    let param = scope.gen_.types.iter().position(|t| t.as_bytes() == s && !s.is_empty() && known.is_none());
    if let Some(i) = param && scope.gen_.is_number(i) {
        diags.push(diag("unknown-type", start, end, format!("`{}` is a number, not a type", shown(s))));
        return None;
    }
    if lx.tok != T::PathSep && !(generic && lx.at_angle()) && known.is_none() {
        if let Some(i) = param { return Some(Type::Param(i as u8)) }
        let missing = match s {
            b"String" => return Some(Type::String),
            b"str" => return Some(Type::Str),
            b"Option" => "`Option` needs the type of its value, as in `Option<i32>`",
            b"Vec" => "`Vec` needs the type of its elements, as in `Vec<i32>`",
            b"self" | b"super" | b"crate" => { diags.push(unexpected(lx, "`::`")); return None }
            // That may also be a `Result` without types, as `use std::fmt::*;` brings it.
            _ => {
                if let Some(p) = prim(s) { return Some(Type::Prim(p)) }
                let name = scope.real(shown(s).into());
                if let Some(i) = FAULTS.iter().position(|f| **f == *name) { return Some(Type::Fault(i as u8)) }
                if matches!(&*name, "String") { return Some(Type::String) }
                return Some(Type::Named(name));
            }
        };
        diags.push(diag("missing-type", start, end, missing.into()));
        return None;
    }
    if let Some(i) = param {
        if lx.tok == T::PathSep { return associated(lx, diags, scope, generic, Type::Param(i as u8), None) }
        diags.push(diag("wrong-count", lx.start, lx.end, format!("the type parameter `{}` takes no arguments", shown(s))));
        return None;
    }
    let mut name: Box<str> = known.unwrap_or_else(|| shown(s).into());
    while lx.tok == T::PathSep {
        lx.next();
        if lx.tok == T::Lt { break }
        if lx.tok != T::Ident && !goes_up(lx, &name) { diags.push(unexpected(lx, "a name")); return None }
        name = format!("{name}::{}", shown(text(lx))).into();
        lx.next();
    }
    let own = scope.has_own_result(&name);
    name = scope.type_name(name);
    if *name == *"String" { return Some(Type::String) }
    if let Some(i) = FAULTS.iter().position(|f| **f == *name) { return Some(Type::Fault(i as u8)) }
    if !(generic && lx.at_angle()) {
        if matches!(&*name, "Vec" | "Option" | "Result") { diags.push(diag("missing-type", start, end, format!("`{name}` needs types here, as in `{name}<i32{}>`", if &*name == "Result" { ", String" } else { "" }))); return None }
        return Some(Type::Named(name));
    }
    let (lives, mut args, assoc) = arguments(lx, diags, scope, nest)?;
    if !assoc.is_empty() { diags.push(diag("syntax", start, lx.prev_end, "only a trait can say what an associated type is".into())); return None }
    let count = args.len();
    let holder = match &*name { "Vec" | "Option" => 1, "Result" => 2, _ => 0 };
    if holder != 0 {
        // The file may have a `Result` of its own that says what the error is.
        if &*name == "Result" && (count == 1 || own) { return Some(Type::Of(Box::new(Of { name, lives, args }))) }
        if count != holder || !lives.is_empty() {
            let m = if holder == 2 { "`Result` takes two types, as in `Result<i32, String>`".into() } else { format!("`{name}` takes one type, as in `{name}<i32>`") };
            diags.push(diag(if count < holder { "missing-type" } else { "wrong-count" }, start, lx.prev_end, m));
            return None;
        }
        let last = args.pop()?;
        return Some(match &*name { "Vec" => Type::Vec(Box::new(last)), "Option" => Type::Option(Box::new(last)), _ => Type::Result(Box::new((args.pop()?, last))) });
    }
    Some(Type::Of(Box::new(Of { name, lives, args })))
}

/// What stands between `<` and `>`: lifetimes, types, and `Name = Type`.
type Arguments = (Vec<Lt>, Vec<Type>, Vec<(Box<str>, Type)>);
pub fn arguments(lx: &mut Lexer, diags: &mut Vec<Diag>, scope: &mut Scope, nest: u32) -> Option<Arguments> {
    argument_list(lx, diags, scope, nest, None)
}

type Constraints = Vec<(Box<str>, Vec<TraitRef>)>;
fn argument_list(lx: &mut Lexer, diags: &mut Vec<Diag>, scope: &mut Scope, nest: u32, mut constraints: Option<&mut Constraints>) -> Option<Arguments> {
    let mut all: Arguments = Default::default();
    lx.next();
    loop {
        if lx.close_angle() { return Some(all) }
        if lx.tok == T::Lifetime {
            all.0.push(scope.life(lx, diags));
            lx.next();
        } else {
            let start = lx.clone();
            if lx.tok == T::Ident { lx.next() }
            if lx.tok == T::Colon && start.tok == T::Ident && let Some(extra) = constraints.as_deref_mut() {
                let name = shown(text(&start)).into();
                lx.next();
                let mut list = vec![];
                if nest >= MAX_NEST { diags.push(unexpected(lx, "a less deeply nested bound")); return None }
                loop {
                    list.push(trait_ref(lx, diags, scope, nest + 1)?);
                    if lx.tok != T::Plus { break }
                    lx.next();
                }
                extra.push((name, list));
            } else if let Some(extra) = constraints.as_deref_mut() && start.tok == T::Ident && is_own_name(lx) {
                // `Item<'a> = T`, of an associated type with lifetimes: a bound of its own.
                let name: Box<str> = shown(text(&start)).into();
                let mut of = crate::families::written(None, own_lives(lx, diags, scope)?);
                lx.next();
                of.assoc.push((name.clone(), ty(lx, diags, true, scope, nest + 1)?));
                extra.push((name, vec![of]));
            } else if lx.tok == T::Eq && start.tok == T::Ident {
                let name = shown(text(&start)).into();
                lx.next();
                all.2.push((name, ty(lx, diags, true, scope, nest + 1)?));
            } else {
                *lx = start;
                if let Some(n) = number(lx, diags, scope) { all.1.push(n?); }
                else {
                let Some(t) = ty(lx, diags, true, scope, nest + 1) else { skip_type(lx); if lx.tok == T::Gt { lx.next() } return None };
                all.1.push(t);
                }
            }
        }
        if lx.tok == T::Comma { lx.next() } else if !matches!(lx.tok, T::Gt | T::Shr | T::Ge | T::ShrEq) { diags.push(unexpected(lx, "`,` or `>`")); return None }
    }
}

/// A number as an argument: written as such, in braces, or a parameter. None if it is something else;
/// what is wrong is said where it is used.
#[allow(clippy::option_option)]
pub fn number(lx: &mut Lexer, diags: &mut Vec<Diag>, scope: &Scope) -> Option<Option<Type>> {
    let from = lx.start;
    match lx.tok {
        T::Int | T::Char | T::True | T::False => lx.next(),
        T::Minus => { lx.next(); if lx.tok == T::Int { lx.next() } }
        T::LBrace => {
            let mut depth = 0;
            loop {
                match lx.tok { T::LBrace => depth += 1, T::RBrace => depth -= 1, T::Eof | T::Bad => return Some(None), _ => {} }
                lx.next();
                if depth == 0 { break }
            }
        }
        T::Open if matches!(marks::group(text(lx)), Group::Expr | Group::Literal | Group::Block) => {
            let mut depth = 0;
            loop {
                match lx.tok { T::Open => depth += 1, T::Close => depth -= 1, T::Eof | T::Bad => return Some(None), _ => {} }
                lx.next();
                if depth == 0 { break }
            }
        }
        T::Ident => {
            let i = scope.gen_.number(text(lx))?;
            lx.next();
            return Some(Some(Type::Number(Box::new(Len::Param(i)))));
        }
        _ => return None,
    }
    let s = &lx.src[from as usize..lx.prev_end as usize];
    let s = marks::bare(s);
    let s = s.strip_prefix(b"{").and_then(|s| s.strip_suffix(b"}")).unwrap_or(s).trim_ascii();
    Some(Some(Type::Number(Box::new(scope.number(s, (from, lx.prev_end), diags)))))
}
impl TraitRef {
    /// Before the name of an associated type: one that this trait asks for may have it too, which `<T as Trait>::Name` does not allow.
    pub fn or_above(&self) -> TraitRef { let mut of = self.clone(); of.assoc.push(Default::default()); of }
    /// Does it say nothing of certain lifetimes? Those of `Fn(&str)` are new for each call.
    pub fn is_quiet(&self) -> bool { self.lives.is_empty() && !self.parts().any(|t| if self.is_call() { t.has_static() } else { !t.lifetimes().is_empty() }) }
}
impl Generics {
    /// Which parameter of this name is a number?
    pub fn number(&self, name: &[u8]) -> Option<u8> { self.numbers.iter().map(|n| n.0).find(|i| self.types[*i as usize].as_bytes() == name) }
    /// The type of a parameter that is a number.
    pub fn type_of(&self, i: usize) -> Option<Prim> { self.numbers.iter().find(|n| n.0 as usize == i).map(|n| n.1) }
    /// Is nothing said of certain lifetimes, or of how long something lasts?
    pub fn is_quiet(&self) -> bool {
        self.outlives.is_empty() && self.lasting.is_empty()
            && self.bounds.iter().all(|b| b.ty.lifetimes().is_empty() && b.of.is_quiet()) && self.opaque.iter().flatten().all(TraitRef::is_quiet)
    }
    pub fn is_loose(&self, i: usize) -> bool { self.loose.contains(&Type::Param(i as u8)) }
    pub fn is_number(&self, i: usize) -> bool { self.numbers.iter().any(|n| n.0 as usize == i) }
}

/// The name of a trait with its arguments.
pub fn trait_ref(lx: &mut Lexer, diags: &mut Vec<Diag>, scope: &mut Scope, nest: u32) -> Option<TraitRef> {
    bound_trait(lx, diags, scope, nest, None)
}
fn bound_trait(lx: &mut Lexer, diags: &mut Vec<Diag>, scope: &mut Scope, nest: u32, subject: Option<&Type>) -> Option<TraitRef> {
    if lx.tok == T::Open && marks::group(text(lx)) == Group::Path {
        lx.next();
        let t = bound_trait(lx, diags, scope, nest + 1, subject)?;
        group_ends(lx, diags)?;
        return Some(t);
    }
    if lx.tok == T::PathSep { from_root(lx) }
    if !matches!(lx.tok, T::Ident | T::Up | T::SelfValue) { diags.push(unexpected(lx, "the name of a trait")); return None }
    let mut name: Box<str> = shown(text(lx)).into();
    lx.next();
    while lx.tok == T::PathSep {
        lx.next();
        if lx.tok != T::Ident && !goes_up(lx, &name) { diags.push(unexpected(lx, "a name")); return None }
        name = format!("{name}::{}", shown(text(lx))).into();
        lx.next();
    }
    name = scope.real(name);
    if lx.tok == T::LParen { return called(lx, diags, scope, nest, name, false) }
    let mut extra = vec![];
    let (lives, args, assoc) = if lx.at_angle() { argument_list(lx, diags, scope, nest, subject.map(|_| &mut extra))? } else { Default::default() };
    let base = TraitRef { name, lives, args, assoc };
    if let Some(t) = subject {
        // T: H<O: Send> also requires <T as H>::O: Send.
        for (i, (name, list)) in extra.iter().enumerate() {
            if extra[..i].iter().any(|a| a.0 == *name) || base.assoc.iter().any(|a| a.0 == *name) {
                diags.push(unexpected(lx, "a single bound per associated type"));
                return None
            }
            if let [own] = &list[..] && crate::families::is_family(&own.name) {
                let of = TraitRef { name: base.name.clone(), lives: base.lives.clone(), args: base.args.clone(), assoc: vec![] };
                scope.gen_.bounds.push(Bound { ty: t.clone(), of: TraitRef { assoc: own.assoc.clone(), ..crate::families::written(Some(of), own.lives.clone()) } });
                continue;
            }
            let ty = Type::Assoc(Box::new((t.clone(), Some(base.or_above()), name.clone())));
            scope.gen_.bounds.extend(list.iter().map(|of| Bound { ty: ty.clone(), of: of.clone() }));
        }
    }
    Some(base)
}
/// What a function gives, after `->`: a type or `!`.
pub fn result_type(lx: &mut Lexer, diags: &mut Vec<Diag>, scope: &mut Scope, nest: u32) -> Option<Type> {
    if lx.tok != T::Not { return ty(lx, diags, true, scope, nest) }
    lx.next();
    Some(Type::Prim(crate::Prim::Never))
}
/// `(A, B) -> C` after `Fn`, or after `fn`, where the parameters may have names.
fn called(lx: &mut Lexer, diags: &mut Vec<Diag>, scope: &mut Scope, nest: u32, name: Box<str>, names: bool) -> Option<TraitRef> {
    lx.next();
    let mark = scope.bound.len();
    let (strict, fresh, hidden) = (std::mem::replace(&mut scope.strict, false), std::mem::replace(&mut scope.fresh, true), scope.hidden);
    let signature = std::mem::replace(&mut scope.signature, true);
    if names { scope.hidden = 0 }
    let mut args = vec![];
    while lx.tok != T::RParen {
        if names && matches!(lx.tok, T::Ident | T::Underscore) {
            let start = lx.clone();
            lx.next();
            if lx.tok == T::Colon { lx.next() } else { *lx = start }
        }
        args.push(ty(lx, diags, true, scope, nest + 1)?);
        if lx.tok == T::Comma { lx.next() } else if lx.tok != T::RParen { diags.push(unexpected(lx, "`,` or `)`")); return None }
    }
    lx.next();
    scope.fresh = false;
    let mut result = Type::default();
    if lx.tok == T::Arrow {
        lx.next();
        let from = lx.start;
        result = result_type(lx, diags, scope, nest + 1)?;
        // A reference in the result borrows from the only parameter that is one.
        let inner: Vec<Vec<Lt>> = args.iter().map(|t| { let mut all = t.lifetimes(); t.only_said(&mut all); all }).collect();
        let one = if inner.iter().map(|all| sources(all)).sum::<usize>() == 1 { inner.concat()[0] } else { ANON };
        // Those of declared types show only when they are looked up, in `Types::filled`.
        let hides = args.iter().any(Type::may_hide);
        if !hides { each_life(&mut result, &|_| 0, &mut |l| if *l == ANON { *l = one }) }
        // What an associated type follows from is not known by it.
        let fixed: Vec<Lt> = args.iter().flat_map(|t| t.lifetimes_in(false)).collect();
        if result.lifetimes().iter().any(|l| *l >= BOUND && !fixed.contains(l)) {
            diags.push(diag("unknown-lifetime", from, lx.prev_end, "a lifetime that `for<..>` declares must be in one of the parameters if it is in the result; if this lasts for ever, write `'static`".into()));
        }
        if !hides && result.lifetimes().contains(&ANON) { diags.push(diag("missing-lifetime", lx.prev_end - 1, lx.prev_end, "this result is a reference, and nothing says what it borrows from; name the lifetime, as in `for<'a> Fn(&'a str, &str) -> &'a str`".into())) }
    }
    scope.signature = signature;
    (scope.strict, scope.fresh, scope.hidden) = (strict, fresh, hidden);
    if !fresh { scope.bound.truncate(mark) }
    let args = vec![if args.is_empty() { Type::default() } else { Type::Tuple(args.into()) }];
    Some(TraitRef { name, lives: vec![], args, assoc: vec![("Output".into(), result)] })
}
/// Every lifetime in a type, also those that the name of a declared type leaves out, of which `count` says
/// how many it has. What is in a function pointer is its own.
pub fn each_life(t: &mut Type, count: &dyn Fn(&str) -> usize, f: &mut dyn FnMut(&mut Lt)) {
    match t {
        Type::Ref(l, t) | Type::RefMut(l, t) => { f(l); each_life(t, count, f) }
        Type::Slice(t) | Type::Vec(t) | Type::Option(t) => each_life(t, count, f),
        Type::Array(a) => each_life(&mut a.0, count, f),
        Type::Tuple(parts) => for p in parts { each_life(p, count, f) },
        Type::Named(name) if count(name) > 0 => {
            *t = Type::Of(Box::new(Of { name: name.clone(), lives: vec![], args: vec![] }));
            each_life(t, count, f)
        }
        Type::Of(of) => {
            if of.lives.is_empty() { of.lives = vec![ANON; count(&of.name)] }
            for l in &mut of.lives { f(l) }
            for p in &mut of.args { each_life(p, count, f) }
        }
        Type::Result(both) => { each_life(&mut both.0, count, f); each_life(&mut both.1, count, f) }
        Type::Assoc(a) => {
            each_life(&mut a.0, count, f);
            if let Some(of) = &mut a.1 { for l in &mut of.lives { f(l) } for p in &mut of.args { each_life(p, count, f) } }
        }
        Type::Dyn(of) => {
            if of.1 != LINK { f(&mut of.1) }
            if of.0.lives.is_empty() && !of.0.is_call() { of.0.lives = vec![ANON; count(&of.0.name)] }
            for l in &mut of.0.lives { f(l) }
            if !of.0.is_call() { for p in of.0.args.iter_mut().chain(of.0.assoc.iter_mut().map(|a| &mut a.1)) { each_life(p, count, f) } }
        }
        _ => {}
    }
}

/// Does `<'a, ..> =` stand here?
fn is_own_name(lx: &Lexer) -> bool {
    let mut look = lx.clone();
    if !look.at_angle() { return false }
    look.next();
    if look.tok != T::Lifetime { return false }
    while matches!(look.tok, T::Lifetime | T::Comma) { look.next() }
    look.close_angle() && look.tok == T::Eq
}
/// A parameter in `t` whose associated type is another one for each lifetime that `for<..>` declares, and that `known` does not
/// say. If a call does not write it, rustc does not wait until it is known.
fn waits(t: &Type, known: &dyn Fn(u8) -> bool) -> Option<u8> {
    let mut found = None;
    t.walk(&mut |t| if let Type::Assoc(a) = t && a.1.as_ref().is_some_and(|of| of.lives.iter().any(|l| *l >= BOUND)) { a.0.walk(&mut |t| if let Type::Param(i) = t && !known(*i) { found = Some(*i) }) });
    found
}
/// Is `t` this parameter, or does it have it so that its type says what that is?
fn says_param(t: &Type, i: u8) -> bool { let mut has = false; t.walk_if(&mut |t| { has |= *t == Type::Param(i); !matches!(t, Type::Assoc(_)) }); has }
/// The same as in `waits`, for a function pointer as a parameter that stands before the one which says it.
pub fn waits_in_pointer(params: &[crate::item::Param], this: Option<&Type>) -> Option<(u8, (u32, u32))> {
    let says = |list: &[crate::item::Param], i: u8| list.iter().any(|p| says_param(&p.ty, i));
    for (k, p) in params.iter().enumerate() {
        let mut found = None;
        p.ty.walk(&mut |t| if let Type::Pointer(of) = t && found.is_none() {
            found = of.parts().find_map(|t| waits(t, &|i| this.is_some_and(|t| says_param(t, i)) || says(&params[..k], i) || !says(&params[k..], i)));
        });
        if let Some(i) = found { return Some((i, p.ty_at)) }
    }
    None
}

/// `for<'a, 'b>`, where `for` is the current token: these belong to what follows.
fn declared_lives(lx: &mut Lexer, diags: &mut Vec<Diag>, scope: &mut Scope) -> Option<()> {
    lx.next();
    if lx.tok != T::Lt { diags.push(unexpected(lx, "`<`")); return None }
    lx.next();
    while lx.tok == T::Lifetime { scope.bound.push(shown(text(lx)).into()); lx.next(); if lx.tok == T::Comma { lx.next() } }
    if !lx.close_angle() { diags.push(unexpected(lx, "`>`")); return None }
    Some(())
}
/// `use<'a, T>` in the bounds of `of`, with `use` as the current token.
#[cold]
#[inline(never)]
fn uses(lx: &mut Lexer, diags: &mut Vec<Diag>, scope: &mut Scope, of: Option<&Type>) -> Option<Uses> {
    let start = lx.start;
    fn wrong(diags: &mut Vec<Diag>, at: (u32, u32), m: &str) -> Option<Uses> { diags.push(diag("syntax", at.0, at.1, m.into())); None }
    let Some(&Type::Opaque(k)) = of else { return wrong(diags, (start, lx.end), "`use<..>` can only stand in an `impl Trait` that a function gives back") };
    if scope.uses.iter().any(|u| u.of == k) { return wrong(diags, (start, lx.end), "`use<..>` stands here twice") }
    let mut u = Uses { of: k, lives: vec![], types: 0, at: (start, start) };
    lx.next();
    if lx.tok != T::Lt { diags.push(unexpected(lx, "`<`")); return None }
    lx.next();
    while matches!(lx.tok, T::Lifetime | T::Ident | T::SelfType) {
        let (name, at) = (text(lx), (lx.start, lx.end));
        if lx.tok == T::Lifetime {
            if u.types != 0 { return wrong(diags, at, "lifetimes stand before the types in `use<..>`") }
            if name == b"'static" { return wrong(diags, at, "`'static` is always there, so it does not stand in `use<..>`") }
            let count = diags.len();
            let l = if name == b"'_" { ANON } else { scope.life(lx, diags) };
            if diags.len() > count { return None }
            if u.lives.contains(&l) { diags.push(diag("syntax", at.0, at.1, format!("`{}` stands here twice", shown(name)))); return None }
            u.lives.push(l);
        } else {
            let own = lx.tok == T::SelfType;
            let Some(i) = (if own { matches!(scope.this, Some(Type::Param(0))).then_some(0) } else { scope.gen_.types.iter().position(|t| t.as_bytes() == name) }) else {
                diags.push(diag("syntax", at.0, at.1, format!("`{}` is no type parameter here; `use<..>` takes only the names of those", shown(name))));
                return None;
            };
            let bit = 1u64.checked_shl(i as u32).unwrap_or(0);
            if u.types & bit != 0 { diags.push(diag("syntax", at.0, at.1, format!("`{}` stands here twice", shown(name)))); return None }
            u.types |= bit;
        }
        lx.next();
        if lx.tok == T::Comma { lx.next() } else { break }
    }
    if !lx.close_angle() { diags.push(unexpected(lx, "`>`")); return None }
    u.at.1 = lx.prev_end;
    Some(u)
}
/// `Trait + Trait + 'a`. The traits go into `list`; `of` is what lifetimes are about.
pub fn bounds(lx: &mut Lexer, diags: &mut Vec<Diag>, scope: &mut Scope, nest: u32, list: &mut Vec<TraitRef>, of: Option<&Type>) -> Option<()> {
    loop {
        if lx.tok == T::PathSep { from_root(lx) }
        match lx.tok {
            T::Lifetime => {
                let l = scope.life(lx, diags);
                lx.next();
                if let Some(t) = of { scope.gen_.lasting.push((t.clone(), l)) }
            }
            _ if text(lx) == b"use" => {
                let u = uses(lx, diags, scope, of)?;
                scope.uses.push(u);
            }
            T::Question => {
                lx.next();
                if text(lx) != b"Sized" { diags.push(unexpected(lx, "`Sized`")); return None }
                let this = of.cloned().unwrap_or(Type::Param(0));
                if scope.gen_.loose.contains(&this) { diags.push(diag("syntax", lx.start, lx.end, "`?Sized` stands here twice".into())); return None }
                lx.next();
                scope.gen_.loose.push(this);
            }
            T::Ident | T::Up | T::SelfValue | T::For | T::LParen | T::Open => {
                let mark = scope.bound.len();
                let group = lx.tok == T::LParen;
                if group { lx.next() }
                if lx.tok == T::For { declared_lives(lx, diags, scope)?; }
                let (from, made) = (lx.start, scope.gen_.bounds.len());
                list.push(bound_trait(lx, diags, scope, nest, of.filter(|t| matches!(t, Type::Param(_))))?);
                // The copies know what gives `!` only as something that gives `()`.
                if let Some([(_, Type::Prim(Prim::Never))]) = list.last().map(|b| &b.assoc[..]) {
                    diags.push(diag("unsupported", from, lx.prev_end, "a bound for functions that never return is not supported; take a pointer such as `fn(i32) -> !`, or let the bound end with a result, as in `F: Fn(i32) -> R`".into()));
                    return None;
                }
                if scope.lasts && let Some(i) = list.last().into_iter().chain(scope.gen_.bounds[made..].iter().map(|b| &b.of)).filter(|b| !b.is_call()).flat_map(TraitRef::parts).find_map(|t| waits(t, &|i| of.is_none_or(|t| { let mut has = false; t.walk(&mut |t| has |= *t == Type::Param(i)); has }) || scope.this.as_ref().is_some_and(|t| says_param(t, i)))) {
                    let name = scope.gen_.types.get(i as usize).filter(|n| !n.is_empty()).map_or("impl Trait", |n| n);
                    diags.push(diag("unsupported", from, lx.prev_end, format!("a bound with `for<..>` that names a type of `{name}` is only supported for something that has `{name}` in it: Rust often cannot tell in a call what it is; use one named lifetime instead of `for<..>`")));
                    return None;
                }
                scope.bound.truncate(mark);
                if group { if lx.tok != T::RParen { diags.push(unexpected(lx, "`)`")); return None } lx.next() }
            }
            _ if list.is_empty() && matches!(of, None | Some(Type::Opaque(_))) && !scope.gen_.loose.contains(of.unwrap_or(&Type::Param(0))) => { diags.push(unexpected(lx, "the name of a trait")); return None }
            _ => return Some(()),
        }
        if lx.tok != T::Plus { return Some(()) }
        lx.next();
    }
}

/// `<'a, T: Bound>` after a name, with `<` as the current token. False after an error.
pub fn generics(lx: &mut Lexer, diags: &mut Vec<Diag>, scope: &mut Scope) -> bool {
    lx.next();
    // Bounds may mention what comes later, so take the names first.
    let mut look = lx.clone();
    let mut depth = 0;
    let mut fresh = true;
    while !matches!(look.tok, T::Eof | T::Bad | T::LBrace) && !(depth == 0 && matches!(look.tok, T::Gt | T::Ge | T::Shr | T::ShrEq) || depth == 1 && look.tok == T::Shr) {
        let number = fresh && depth == 0 && look.tok == T::Const;
        if number { look.next() }
        let name = text(&look);
        if fresh && depth == 0 && matches!(look.tok, T::Lifetime | T::Ident) {
            let life = look.tok == T::Lifetime;
            if number { scope.gen_.numbers.push((scope.gen_.types.len() as u8, Prim::Usize)) }
            let list = if life { &mut scope.gen_.lives } else { &mut scope.gen_.types };
            let (s, e) = (look.start, look.end);
            if matches!(name, b"'static" | b"'_") {
                diags.push(diag("reserved-name", s, e, format!("`{}` cannot be declared; choose another name", shown(name))));
            } else if list.iter().any(|l| l.as_bytes() == name) {
                diags.push(diag("duplicate-name", s, e, format!("{} `{}` is declared twice", if life { "lifetime" } else { "type" }, shown(name))));
            } else if list.len() >= 32 {
                diags.push(diag("unsupported", s, e, "more than 32 type parameters or lifetimes are not supported".into()));
                return false;
            } else if !life && (prim(name).is_some() || matches!(name, b"String" | b"Vec" | b"Option" | b"Result" | b"str" | b"std" | b"core")) {
                diags.push(diag("reserved-name", s, e, format!("`{}` is the name of a built-in type", shown(name))));
            }
            list.push(shown(name).into());
        }
        fresh = look.tok == T::Comma && depth == 0;
        match look.tok { T::Lt | T::LParen | T::LBracket => depth += 1, T::Gt | T::RParen | T::RBracket => depth -= 1, T::Shl => depth += 2, T::Shr => depth -= 2, _ => {} }
        look.next();
    }
    loop {
        if lx.close_angle() { return true }
        match lx.tok {
            T::Lifetime => {
                let l = scope.life(lx, diags);
                lx.next();
                if lx.tok == T::Colon { lx.next(); outlive(lx, diags, scope, l) }
            }
            T::Ident => {
                let name = text(lx);
                let i = scope.gen_.types.iter().rposition(|t| t.as_bytes() == name).unwrap_or(0);
                lx.next();
                if lx.tok == T::Colon {
                    lx.next();
                    let (t, mut list) = (Type::Param(i as u8), vec![]);
                    let old = (std::mem::replace(&mut scope.strict, true), std::mem::replace(&mut scope.counted, false));
                    let fine = bounds(lx, diags, scope, 0, &mut list, Some(&t));
                    (scope.strict, scope.counted) = old;
                    if fine.is_none() { return false }
                    scope.gen_.bounds.extend(list.into_iter().map(|of| Bound { ty: t.clone(), of }));
                }
                if !default(lx, diags, scope, i as u8) { return false }
            }
            T::Const => {
                lx.next();
                let Some(i) = scope.gen_.number(text(lx)) else { diags.push(unexpected(lx, "a name")); return false };
                lx.next();
                if lx.tok != T::Colon { diags.push(unexpected(lx, "`:` and the type of the number")); return false }
                lx.next();
                let (start, end) = (lx.start, lx.end);
                match ty(lx, diags, true, scope, 0) {
                    Some(Type::Prim(p)) if !matches!(p, Prim::Unit | Prim::F32 | Prim::F64 | Prim::I128 | Prim::U128) => for n in &mut scope.gen_.numbers { if n.0 == i { n.1 = p } },
                    Some(_) => { diags.push(diag("unsupported", start, end, "the type of a constant parameter must be an integer up to 64 bits, `bool` or `char`; use `usize` or `u64` instead".into())); return false }
                    None => return false,
                }
                if !default(lx, diags, scope, i) { return false }
            }
            _ => { diags.push(unexpected(lx, "`>`")); return false }
        }
        if lx.tok == T::Comma { lx.next() } else if !matches!(lx.tok, T::Gt | T::Shr | T::Ge | T::ShrEq) { diags.push(unexpected(lx, "`,` or `>`")); return false }
    }
}
/// `= Type` after the parameter with this number, if it stands here. False after an error.
fn default(lx: &mut Lexer, diags: &mut Vec<Diag>, scope: &mut Scope, i: u8) -> bool {
    let at = (lx.prev_end, lx.prev_end + 1);
    if lx.tok != T::Eq {
        if !scope.gen_.defaults.is_empty() { diags.push(diag("syntax", at.0, at.1, "those with a default must be the last ones".into())) }
        return true;
    }
    lx.next();
    let start = lx.start;
    let t = match number(lx, diags, scope) { Some(n) => n, None => ty(lx, diags, true, scope, 0) };
    let Some(t) = t else { return false };
    let mut late = false;
    t.walk(&mut |t| late |= matches!(t, Type::Param(j) if *j >= i) || matches!(t, Type::Number(n) if matches!(**n, Len::Param(j) if j >= i)) || matches!(t, Type::Array(a) if matches!(a.1, Len::Param(j) if j >= i)));
    if late { diags.push(diag("unknown-type", start, lx.prev_end, "a default can only name the parameters before it".into())) }
    scope.gen_.defaults.push((i, t));
    true
}
/// Only a type or trait can have them.
#[inline]
pub fn no_defaults(diags: &mut Vec<Diag>, scope: &mut Scope, at: (u32, u32)) { if !scope.gen_.defaults.is_empty() { refuse_defaults(diags, scope, at) } }
#[cold]
fn refuse_defaults(diags: &mut Vec<Diag>, scope: &mut Scope, at: (u32, u32)) {
    scope.gen_.defaults = Few(None);
    diags.push(diag("syntax", at.0, at.1, "defaults for parameters are only possible in a `struct`, `enum`, `type` or `trait`".into()))
}
/// `'b + 'c` after `'a:`
fn outlive(lx: &mut Lexer, diags: &mut Vec<Diag>, scope: &mut Scope, l: Lt) {
    while lx.tok == T::Lifetime {
        if text(lx) == b"'_" { diags.push(diag("reserved-name", lx.start, lx.end, "`'_` says nothing here; name a lifetime".into())) }
        let other = scope.life(lx, diags);
        scope.gen_.outlives.push((l, other));
        lx.next();
        if lx.tok != T::Plus { return }
        lx.next();
    }
}

/// `where T: Trait, ..`, if it stands here. False after an error.
pub fn where_clauses(lx: &mut Lexer, diags: &mut Vec<Diag>, scope: &mut Scope) -> bool {
    if lx.tok != T::OtherKw || text(lx) != b"where" { return true }
    lx.next();
    let old = (std::mem::replace(&mut scope.strict, true), std::mem::replace(&mut scope.counted, false));
    let fine = clauses(lx, diags, scope);
    (scope.strict, scope.counted) = old;
    fine
}
fn clauses(lx: &mut Lexer, diags: &mut Vec<Diag>, scope: &mut Scope) -> bool {
    while !matches!(lx.tok, T::LBrace | T::Semi | T::Eof) {
        if lx.tok == T::Lifetime {
            let l = scope.life(lx, diags);
            lx.next();
            if lx.tok != T::Colon { diags.push(unexpected(lx, "`:`")); return false }
            lx.next();
            outlive(lx, diags, scope, l);
        } else {
            let mark = scope.bound.len();
            if lx.tok == T::For && declared_lives(lx, diags, scope).is_none() { return false }
            let Some(t) = ty(lx, diags, true, scope, 0) else { return false };
            if lx.tok != T::Colon { diags.push(unexpected(lx, "`:`")); return false }
            lx.next();
            let mut list = vec![];
            let (before, says) = ((scope.gen_.lasting.len(), scope.gen_.loose.len()), (lx.start.saturating_sub(1), lx.start));
            if bounds(lx, diags, scope, 0, &mut list, Some(&t)).is_none() { return false }
            let outer = scope.gen_.around.as_ref().map_or(0, |a| a.gen_.types.len());
            if scope.gen_.loose.len() > before.1 && !matches!(t, Type::Param(i) if i as usize >= outer && &*scope.gen_.types[i as usize] != "Self") {
                diags.push(diag("syntax", says.0, says.1, "`?Sized` can only be said of a type parameter, where that is declared".into()));
                return false;
            }
            // `X: {}` only says that there is such a type, not even that it has a size: see `Types::enter`.
            if list.is_empty() && before == (scope.gen_.lasting.len(), scope.gen_.loose.len()) && !matches!(t, Type::Param(_)) {
                let mut plain = t.lifetimes().is_empty();
                t.walk(&mut |t| plain &= !matches!(t, Type::Ref(..) | Type::RefMut(..) | Type::Str | Type::Slice(_) | Type::Dyn(_) | Type::Pointer(_)));
                if !plain {
                    diags.push(diag("unsupported", says.0, says.1, "a type that nothing is asked of is not supported in a `where` if it has references or no size; leave it out".into()));
                    return false;
                }
                scope.gen_.loose.push(t.clone());
            }
            scope.gen_.bounds.extend(list.into_iter().map(|of| Bound { ty: t.clone(), of }));
            scope.bound.truncate(mark);
        }
        if lx.tok == T::Comma { lx.next() } else { break }
    }
    true
}

/// `[T]` or `[T; N]`
fn list(lx: &mut Lexer, diags: &mut Vec<Diag>, scope: &mut Scope, nest: u32) -> Option<Type> {
    lx.next();
    let elem = ty(lx, diags, true, scope, nest + 1);
    if elem.is_some() && lx.tok == T::RBracket {
        lx.next();
        return Some(Type::Slice(Box::new(elem?)));
    }
    if lx.tok != T::Semi {
        if elem.is_some() { diags.push(unexpected(lx, "`;` or `]`")) }
        while !matches!(lx.tok, T::Eof | T::Bad | T::RBracket | T::LBrace | T::RBrace) { lx.next() }
        if lx.tok == T::RBracket { lx.next() }
        return None;
    }
    lx.next();
    let from = lx.start;
    let mut depth = 0;
    while !matches!(lx.tok, T::Eof | T::Bad) && !(lx.tok == T::RBracket && depth == 0) {
        match lx.tok {
            T::LParen | T::LBracket | T::LBrace => depth += 1,
            T::RParen | T::RBracket | T::RBrace => depth -= 1,
            _ => {}
        }
        if depth < 0 { break }
        lx.next();
    }
    let to = lx.prev_end;
    if lx.tok != T::RBracket || to <= from {
        if elem.is_some() { diags.push(unexpected(lx, if to <= from { "a length" } else { "`]`" })) }
        return None;
    }
    lx.next();
    let len = marks::bare(&lx.src[from as usize..to as usize]);
    let len = match crate::item::simple_const(Prim::Usize as Tv, len) {
        Some(n) => Len::Value(n),
        None if len == b"_" && lx.open => Len::Open,
        None => scope.number(len, (from, to), diags),
    };
    if let Len::Param(i) = len && let Some(of) = scope.gen_.type_of(i as usize).filter(|t| *t != Prim::Usize) {
        diags.push(diag("type-mismatch", from, to, format!("the length of an array is a `usize`, and this parameter is a `{}`", crate::item::prim_name(of as Tv))));
    }
    Some(Type::Array(Box::new((elem?, len))))
}

/// Skip the rest of a type we do not support: up to `,` `)` `=` `;` `{` outside brackets.
pub fn skip_type(lx: &mut Lexer) {
    let mut depth = 0i32;
    loop {
        match lx.tok {
            T::Eof | T::Bad | T::LBrace | T::RBrace => return,
            T::Comma | T::Eq | T::RParen | T::RBracket if depth <= 0 => return,
            T::Semi if depth <= 0 => return,
            T::LParen | T::LBracket | T::Lt => depth += 1,
            T::RParen | T::RBracket | T::Gt => depth -= 1,
            T::Shl => depth += 2,
            T::Shr => depth -= 2,
            _ => {}
        }
        lx.next();
    }
}
