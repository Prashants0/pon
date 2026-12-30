//! What stands for the arguments that a type or trait leaves out, as in `struct Grid<T = u8>`. They are put into every
//! written type right after a file is read, so that nobody else has to know of them.
use crate::instance::subst_type;
use crate::written::{ANON, Around, Generics, Of, TraitRef, Type};
use crate::{Diag, FnSig, diag, Item, Sig, Sigs, SymId};
use std::sync::Arc;

/// A default may have defaults in it too.
const MAX_DEPTH: u32 = 16;

impl Sig {
    /// The parameters of a type or trait.
    #[inline]
    fn open(&self) -> Option<&Generics> {
        match self { Sig::Struct(s) => s.generics.as_deref(), Sig::Alias(a) => a.generics.as_deref(), Sig::Trait(t) => Some(&t.around.gen_), _ => None }
    }
    #[inline]
    pub(crate) fn has_defaults(&self) -> bool { self.open().is_some_and(|g| !g.defaults.is_empty()) || matches!(self, Sig::Trait(t) if !t.families.is_empty()) }
}

/// Put them into what the items of a file declare, if there are any.
pub(crate) fn fill_items(items: &mut Vec<Item>, src: &str) -> Result<(), Vec<Diag>> {
    // Nearly no file has any, and most items are functions.
    let any = items.iter().any(|i| match &i.sig { Sig::Fn(_) => false, Sig::Trait(t) if t.assoc.iter().any(|a| a.own.is_some()) => true, Sig::Impl(s) => !s.families.is_empty(), s => s.has_defaults() });
    if any { fill_these(items, src) } else { Ok(()) }
}
#[cold]
#[inline(never)]
fn fill_these(items: &mut Vec<Item>, src: &str) -> Result<(), Vec<Diag>> {
    if items.iter().any(|i| match &i.sig { Sig::Trait(t) => t.assoc.iter().any(|a| a.own.is_some()), Sig::Impl(s) => !s.families.is_empty(), _ => false }) { crate::families::split(items)? }
    if !items.iter().any(|i| i.sig.has_defaults()) { return Ok(()) }
    let mut sigs = Sigs::new();
    for i in items.iter() { let s = sigs.intern(&i.name); sigs.set(s, Some(i.sig.clone())) }
    let f = Filler { sigs: &sigs, endless: Default::default(), known: Default::default() };
    for i in items.iter() {
        for d in i.sig.open().iter().flat_map(|g| g.defaults.iter()) { f.fill(&mut d.1.clone(), 0) }
        if f.endless.get() {
            let name = i.name.rsplit("::").next().unwrap_or("");
            let at = i.start + src.get(i.start as usize..i.end as usize).and_then(|t| t.find(name)).unwrap_or(0) as u32;
            return Err(vec![diag("recursive-type", at, at + name.len() as u32, format!("the default of a parameter of `{name}` needs itself; write its arguments"))]);
        }
    }
    for i in items {
        f.enter(match &i.sig { Sig::Trait(t) => Some(&t.around), Sig::Impl(s) => Some(&s.around), _ => None });
        match &mut i.sig {
            Sig::Fn(s) => { f.function(s); f.own_block(&i.name, s) }
            Sig::Struct(s) => {
                if let Some(g) = &s.generics { f.known.replace(g.clone()); }
                f.shared(&mut s.generics);
                for x in s.fields.iter_mut().chain(s.variants.iter_mut().flatten().flat_map(|v| &mut v.fields)) { f.fill(&mut x.ty, 0) }
            }
            Sig::Const(c) => f.fill(&mut c.ty, 0),
            Sig::Trait(t) => {
                f.around(&mut t.around);
                for s in &mut t.supers { f.of_trait(s, Some(&Type::Param(0)), 0) }
                for a in &mut t.assoc {
                    let this = Type::Assoc(Box::new((Type::Param(0), None, a.name.clone())));
                    for b in &mut a.bounds { f.of_trait(b, Some(&this), 0) }
                }
                for m in &mut t.methods { f.function(&mut m.sig) }
            }
            Sig::Impl(s) => {
                f.around(&mut s.around);
                f.of_trait(&mut s.of, Some(&s.around.this), 0);
                for a in &mut s.assoc { f.fill(&mut a.1, 0) }
            }
            Sig::Alias(a) => { f.shared(&mut a.generics); f.fill(&mut a.ty, 0) }
            Sig::Use(_) | Sig::Modules(_) => {}
        }
    }
    Ok(())
}
/// The same for the types in the body of a function.
#[cold]
#[inline(never)]
pub(crate) fn fill_body(sigs: &Sigs, scope: &crate::written::Scope, types: &mut [(Type, (u32, u32))]) { if types.is_empty() { return } let f = Filler { sigs, endless: Default::default(), known: known(scope).into() }; for t in types { f.fill(&mut t.0, 0) } }

/// The same for the header of a function, which is read again there.
#[cold]
#[inline(never)]
pub(crate) fn fill_header(sigs: &Sigs, h: &mut crate::item::Header) {
    let f = Filler { sigs, endless: Default::default(), known: known(&h.scope).into() };
    for t in h.params.iter_mut().map(|p| &mut p.ty).chain([&mut h.ret]).chain(&mut h.scope.this) { f.fill(t, 0) }
    f.generics(&mut h.scope.gen_);
    if let Some(of) = &mut h.scope.of { f.of_trait(of, h.scope.this.as_ref(), 0) }
}

/// What is known in a function of its types.
fn known(scope: &crate::written::Scope) -> Arc<Generics> {
    let around = scope.this.clone().map(|this| Arc::new(Around { gen_: Generics::default(), this, of: scope.of.clone() }));
    Arc::new(Generics { bounds: scope.gen_.bounds.clone(), around, ..Generics::default() })
}

struct Filler<'a> {
    sigs: &'a Sigs,
    /// A default needs itself.
    endless: std::cell::Cell<bool>,
    /// What the declaration that is looked at says of its types.
    known: std::cell::RefCell<Arc<Generics>>,
}
impl Filler<'_> {
    fn look(&self, name: &str) -> Option<(SymId, &Generics)> { let (s, sig) = self.sigs.look(name, false)?; Some((s, sig.open().filter(|g| !g.defaults.is_empty())?)) }

    fn enter(&self, around: Option<&Arc<Around>>) { self.known.replace(Arc::new(Generics { around: around.cloned(), ..Generics::default() })); }
    fn function(&self, s: &mut FnSig) {
        if let Some(g) = &s.generics { self.known.replace(g.clone()); }
        for t in s.params.iter_mut().chain([&mut s.ret]) { self.fill(t, 0) }
        self.shared(&mut s.generics);
    }
    /// `impl Name { .. }` is for the one with the defaults, not for every one.
    fn own_block(&self, name: &str, s: &mut FnSig) {
        let Some((owner, _)) = name.rsplit_once("::").filter(|o| !o.0.starts_with('<')) else { return };
        if s.generics.as_ref().is_some_and(|g| g.around.is_some()) || !matches!(self.sigs.look(owner, false), Some((_, Sig::Struct(_)))) || self.look(owner).is_none() { return }
        let mut this = Type::Named(owner.into());
        self.fill(&mut this, 0);
        let g = s.generics.get_or_insert_default();
        Arc::make_mut(g).around = Some(Arc::new(Around { gen_: Generics::default(), this, of: None }));
    }
    fn shared(&self, g: &mut Option<Arc<Generics>>) { if let Some(g) = g { self.generics(Arc::make_mut(g)) } }
    fn generics(&self, g: &mut Generics) {
        for b in &mut g.bounds { self.fill(&mut b.ty, 0); self.of_trait(&mut b.of, Some(&b.ty), 0) }
        for t in g.loose.iter_mut().chain(g.lasting.iter_mut().map(|l| &mut l.0)).chain(g.defaults.iter_mut().map(|d| &mut d.1)) { self.fill(t, 0) }
        for t in g.opaque.iter_mut().flatten() { self.of_trait(t, None, 0) }
        if let Some(a) = &mut g.around { self.around(a) }
    }
    fn around(&self, a: &mut Arc<Around>) {
        let a = Arc::make_mut(a);
        self.fill(&mut a.this, 0);
        self.generics(&mut a.gen_);
        if let Some(of) = &mut a.of { self.of_trait(of, Some(&a.this), 0) }
    }
    /// The defaults after these `args`, or None if there is not one for each that is missing.
    fn missing(&self, g: &Generics, lives: &[u8], mut args: Vec<Type>, depth: u32) -> Option<Vec<Type>> {
        let lives = if lives.is_empty() { vec![ANON; g.lives.len()] } else { lives.to_vec() };
        while args.len() < g.types.len() {
            let (_, t) = g.defaults.iter().find(|d| d.0 as usize == args.len())?;
            let mut t = subst_type(t, &lives, &args);
            self.fill(&mut t, depth + 1);
            args.push(t);
        }
        Some(args)
    }
    /// `this`: what has the trait, if it is known. A default may name that.
    fn of_trait(&self, t: &mut TraitRef, this: Option<&Type>, depth: u32) {
        // `Trait<Item<'a> = T>` is written with a number until here.
        if crate::families::is_family(&t.name) && let (Some(this), [(name, _)]) = (this, &t.assoc[..]) {
            let (name, assoc) = (name.clone(), t.assoc.clone());
            crate::families::find(self.sigs, &self.known.borrow(), this, t, &name, true);
            t.assoc = assoc;
        }
        for a in t.args.iter_mut().chain(t.assoc.iter_mut().map(|a| &mut a.1)) { self.fill(a, depth) }
        let Some((_, g)) = self.look(&t.name) else { return };
        if depth > MAX_DEPTH || t.args.len() + 1 >= g.types.len() { return }
        // What is not known has a number that nobody else has, and the trait stays as it is written if it is needed.
        const UNKNOWN: Type = Type::Param(u8::MAX);
        let args = [&[this.cloned().unwrap_or(UNKNOWN)], &t.args[..]].concat();
        let Some(all) = self.missing(g, &t.lives, args, depth) else { return };
        let mut open = false;
        for a in &all[1..] { a.walk(&mut |t| open |= *t == UNKNOWN) }
        if !open { t.args = all[1..].to_vec() }
    }
    fn fill(&self, t: &mut Type, depth: u32) {
        if depth > MAX_DEPTH { return self.endless.set(true) }
        match t {
            Type::Named(name) => if let Some((_, g)) = self.look(name) && let Some(args) = self.missing(g, &[], vec![], depth) {
                *t = Type::Of(Box::new(Of { name: name.clone(), lives: vec![], args }));
            },
            Type::Of(of) => {
                for a in &mut of.args { self.fill(a, depth) }
                if let Some((_, g)) = self.look(&of.name) && of.args.len() < g.types.len() && let Some(args) = self.missing(g, &of.lives, of.args.clone(), depth) { of.args = args }
            }
            Type::Assoc(a) => {
                self.fill(&mut a.0, depth);
                if let Some(of) = &mut a.1 { if crate::families::is_family(&of.name) { crate::families::find(self.sigs, &self.known.borrow(), &a.0, of, &a.2, false) } self.of_trait(of, Some(&a.0), depth) }
            }
            Type::Array(a) => self.fill(&mut a.0, depth),
            Type::Slice(t) | Type::Ref(_, t) | Type::RefMut(_, t) | Type::Vec(t) | Type::Option(t) => self.fill(t, depth),
            Type::Tuple(parts) => for p in parts { self.fill(p, depth) },
            Type::Result(both) => { self.fill(&mut both.0, depth); self.fill(&mut both.1, depth) }
            Type::Pointer(of) => self.of_trait(of, None, depth),
            Type::Dyn(of) => self.of_trait(&mut of.0, None, depth),
            Type::Hidden(of) => for t in &mut of.1 { self.fill(t, depth) },
            Type::Prim(_) | Type::Param(_) | Type::Opaque(_) | Type::String | Type::Str | Type::Fault(_) | Type::Open | Type::Closure(_) | Type::Number(_) => {}
        }
    }
}
