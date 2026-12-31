//! Which types have which traits: from the bounds of the function being checked, from what the
//! language itself gives, and from the implementations in the file and in the library.
use crate::instance::{self, Calls, Made, is_std};
use crate::types::*;
use crate::written::{Generics, TraitRef};
use crate::{ImplSig, Known, Len, Sig, TraitSig, Type};
use pon_ir::SymId;

/// `args[0]: of<args[1], ..>`
#[derive(Clone, PartialEq, Debug)]
pub struct Trait { pub of: SymId, pub args: Vec<Tv> }
/// Something that must be so, asked again until the types in it are known enough.
#[derive(Clone, Debug)]
pub struct Want {
    pub is: Trait,
    /// The types that associated ones, by name, must be.
    pub assoc: Vec<(Box<str>, Tv)>,
    /// What needs it.
    pub at: (u32, u32),
    /// The bound that says so.
    pub by: Option<Origin>,
    /// The open variables in it when it was last asked and nobody could tell, and what is known of them.
    /// While these are the same, so is the answer. None if it can depend on more.
    pub open: Option<Box<[(Tv, Tv)]>>,
}
/// Why a type has a trait.
#[derive(Clone, Debug)]
pub enum Reason {
    /// A bound says so.
    Given,
    /// The compiler knows how.
    Built,
    /// This `impl`, with these for its type parameters.
    Impl(SymId, Vec<Tv>),
}
#[derive(Clone, Debug)]
pub enum Answer { Yes(Reason), No, Wait }

/// How deeply implementations may need others.
use crate::MAX_LEVELS as MAX_DEPTH;
/// How many may be tried until it is clear whether a type has a trait.
const MAX_TRIED: u32 = 1 << 16;
/// How large the types may be that a function is made for.
const MAX_NODES: usize = 2000;
/// So many are looked through one by one.
const FEW_FOUND: usize = 32;
/// How many lifetimes may be in them.
const MAX_SLOTS: usize = 1 << 14;

/// So often `deref` may lead on to another type with one.
const MOST_TARGETS: usize = 50;

impl<'s> Types<'s> {
    // -------------------------------------------- Equal types

    pub fn find(&self, t: Tv) -> Tv { self.vars.find(t) }
    fn is_int(&self, t: Tv) -> bool { is_int_ty(t) || is_var(t) && self.vars.state(t) == INT }
    fn is_float(&self, t: Tv) -> bool { is_float_ty(t) || is_var(t) && self.vars.state(t) == FLOAT }
    fn is_unknown(&self, t: Tv) -> bool { is_var(t) && self.vars.state(t) <= ANY }

    /// Make two types equal, if they can be.
    pub fn unify(&self, a: Tv, b: Tv) -> bool {
        let (a, b) = (self.find(a), self.find(b));
        if a == b || a == ERR || b == ERR { return true }
        // Bind an unknown before a number, and otherwise the newer variable,
        // which keeps paths short.
        let a_first = is_var(a) && (!is_var(b) || self.is_unknown(a) || !self.is_unknown(b) && a > b);
        let (v, other) = if a_first { (a, b) } else { (b, a) };
        if !is_var(v) {
            let all = |a: &[Tv], b: &[Tv]| a.len() == b.len() && (self.is_many(a) || a.iter().zip(b).all(|(p, q)| self.unify(*p, *q)));
            if let (Some(a), Some(b)) = (self.as_struct(a), self.as_struct(b)) {
                if a.sym != b.sym { return a.closure.is_some() && self.names_alike(a, b, true) }
                return a.markers == b.markers && !a.args.is_empty() && all(&a.args, &b.args)
            }
            if let Some((a, b)) = self.hide_alike(a, b) { return all(a, b) }
            let (Some(a), Some(b)) = (self.get(a), self.get(b)) else { return self.same(a, b) };
            // A `&T` can turn out to be a `&str`.
            match (a.kind, b.kind) { (Kind::Ref, Kind::RefStr) => return self.unify(a.elem, STR), (Kind::RefStr, Kind::Ref) => return self.unify(STR, b.elem), _ => {} }
            if a.kind != b.kind || a.len != b.len && !(a.kind == Kind::Array && self.unify(self.len_type(a.len), self.len_type(b.len))) { return false }
            if !a.kind.is_compound() { return self.unify(a.elem, b.elem) }
            return all(self.parts_of(a), self.parts_of(b));
        }
        let state = self.vars.state(v);
        if state == INT && !self.is_int(other) || state == FLOAT && !self.is_float(other) { return false }
        if other >= STRUCT {
            let open = std::cell::Cell::new(0);
            if self.any(&self.vars, other, &|t| { open.set(open.get() + is_var(t) as u32); t == v }) { return false }
            if open.get() > 0 { self.left_open(open.get()) }
        }
        if state == ANY_NEVER && is_var(other) && self.vars.state(other) == ANY { self.vars.set(other, ANY_NEVER); }
        if other >= STRUCT && !self.unsized_vars.get() && self.is_unsized(other) { self.unsized_vars.set(true) }
        self.vars.set(v, other);
        self.changes.set(self.changes.get() + 1);
        true
    }
    /// Are they the same type already?
    pub fn same(&self, a: Tv, b: Tv) -> bool {
        let (a, b) = (self.find(a), self.find(b));
        if a == b { return true }
        // The last first: in a chain of iterators that is a closure, which tells at once.
        let all = |a: &[Tv], b: &[Tv]| a.len() == b.len() && (self.is_many(a) || a.iter().zip(b).rev().all(|(p, q)| self.same(*p, *q)));
        if let (Some(a), Some(b)) = (self.as_struct(a), self.as_struct(b)) {
            if a.sym != b.sym { return a.closure.is_some() && self.names_alike(a, b, false) }
            return a.markers == b.markers && !a.args.is_empty() && all(&a.args, &b.args)
        }
        if let Some((a, b)) = self.hide_alike(a, b) { return all(a, b) }
        let (Some(a), Some(b)) = (self.get(a), self.get(b)) else { return is_param(a) && is_param(b) && self.follow_alike(a, b) };
        a.kind == b.kind && a.len == b.len && if a.kind.is_compound() { all(self.parts_of(a), self.parts_of(b)) } else { self.same(a.elem, b.elem) }
    }
    /// Are these the same function by its name, with the same types? `make`: they are made equal if they can be.
    #[cold]
    #[inline(never)]
    fn names_alike(&self, a: &Struct, b: &Struct, make: bool) -> bool {
        let of = |s: &Struct| self.closures.get(s.closure? as usize);
        let (Some(a), Some(b)) = (of(a), of(b)) else { return false };
        let (Some(p), Some(q)) = (&a.names, &b.names) else { return false };
        let one = |a: Tv, b: Tv| if make { self.unify(a, b) } else { self.same(a, b) };
        p.0 == q.0 && p.1.len() == q.1.len() && p.1.iter().zip(&q.1).all(|(a, b)| one(*a, *b)) && one(a.params, b.params) && one(a.ret, b.ret)
    }
    /// The type parameters of two calls whose results hide the same: these may have become known only later.
    fn hide_alike(&self, a: Tv, b: Tv) -> Option<(&[Tv], &[Tv])> {
        if !is_param(a) || !is_param(b) { return None }
        let ((f, a, i), (g, b, j)) = (self.param(a).hidden.as_ref()?, self.param(b).hidden.as_ref()?);
        (f == g && i == j).then_some((a, b))
    }
    /// The same for what follows from them.
    fn follow_alike(&self, a: Tv, b: Tv) -> bool {
        let (Some((p, m)), Some((q, n))) = (&self.param(a).of, &self.param(b).of) else { return false };
        m == n && self.all_same(p, q)
    }
    /// What `ask` found for the same.
    fn found_before(&self, is: &Trait) -> Option<Reason> {
        let known = if self.found.len() < FEW_FOUND { self.found.iter().find(|(f, _)| self.all_same(f, is)) } else { self.place(is).map(|i| &self.found[i]) };
        known.or_else(|| self.vars.1.iter().find(|(f, _)| self.all_same(f, is))).map(|f| f.1.clone())
    }
    /// Where in `found` it is.
    fn place(&self, is: &Trait) -> Option<usize> {
        let mut index = self.found_index.borrow_mut();
        index.grow(self.found.len(), |i| self.mark_all(&self.found[i].0));
        index.of(self.mark_all(is)).find(|i| self.found.get(*i).is_some_and(|(f, _)| self.all_same(f, is)))
    }
    /// What `f` gives for the type `name` of something in `found`. Each iterator in a chain asks for that of all before it.
    fn once(&mut self, is: &Trait, name: &str, f: impl FnOnce(&mut Self) -> Result<Tv, Trouble>) -> Result<Tv, Trouble> {
        let Some(at) = (self.found.len() >= FEW_FOUND).then(|| self.place(is)).flatten() else { return f(self) };
        let number = |at: usize| number_of(SymId(0), &[at as Tv]);
        let index = self.named_index.get_mut();
        index.grow(self.named.len(), |i| number(self.named[i].0));
        if let Some(i) = index.of(number(at)).find(|i| self.named.get(*i).is_some_and(|n| n.0 == at && *n.1 == *name)) { return Ok(self.named[i].2) }
        let t = f(self)?;
        if !self.mentions_var(t) { self.named.push((at, name.into(), t)) }
        Ok(t)
    }
    /// All types are known now. What was found for those that had variables in them is worth an index if it is much.
    pub fn settle_found(&mut self) {
        if self.vars.1.len() < FEW_FOUND { return }
        for (is, why) in std::mem::take(&mut self.vars.1) {
            let Reason::Impl(sym, env) = &why else { continue };
            let mut all = |list: &[Tv]| list.iter().map(|t| self.frozen(*t)).collect::<Option<Vec<Tv>>>();
            match (all(&is.args), all(env)) {
                (Some(args), Some(env)) => self.found.push((Trait { of: is.of, args }, Reason::Impl(*sym, env))),
                _ => self.vars.1.push((is, why)),
            }
        }
    }
    /// A number that is equal for all that `all_same` takes for the same.
    fn mark_all(&self, is: &Trait) -> u64 { number_of(is.of, &is.args.iter().map(|t| self.mark(*t, 4)).collect::<Vec<_>>()) }
    fn mark(&self, t: Tv, depth: u32) -> u32 {
        let t = self.find(t);
        if t < PRIMS { return t }
        if depth == 0 || is_var(t) || is_param(t) { return u32::MAX }
        let all = |of: SymId, parts: &[Tv]| { let n = parts.iter().fold(number_of(of, &[]), |all, p| number_of(SymId((all ^ all >> 32) as u32), &[self.mark(*p, depth - 1)])); (n ^ n >> 32) as u32 };
        if let Some(s) = self.as_struct(t) { return if s.args.is_empty() { t } else { all(s.sym, &s.args) } }
        let Some(d) = self.get(t) else { return u32::MAX };
        let kind = SymId(d.kind as u32);
        if d.kind.is_compound() { all(kind, self.parts_of(d)) } else { all(kind, &[d.elem]) }
    }
    /// Is part of it not known at all?
    pub fn is_open(&self, t: Tv) -> bool { self.any(&self.vars, t, &|t| is_var(t) && self.vars.state(t) == ANY) }

    /// A type without anything open as it could be written.
    pub fn write(&self, t: Tv) -> Type {
        let t = self.vars.settle(t);
        if let Some(p) = crate::item::prim_of(t) { return Type::Prim(p) }
        if self.is_enough(16) { return Type::default() }
        let list = |parts: &[Tv]| -> Vec<Type> { parts.iter().map(|p| self.write(*p)).collect() };
        if let Some(s) = self.as_struct(t) {
            if instance::is_made(s.sym) { return Type::Closure(s.sym.0) }
            let name = self.sigs.name(s.sym);
            let name: Box<str> = if is_std(s.sym) { format!("::{name}").into() } else { name.into() };
            if s.object {
                let mut args = list(&s.args);
                let mut names: Vec<Box<str>> = self.trait_sig(s.sym).map_or(vec![], |t| t.assoc.iter().map(|a| a.name.clone()).collect());
                // The last one of `dyn Fn(A) -> B` is not a type.
                if s.closure.is_some() { args.pop(); names = vec!["Output".into()] }
                let assoc = names.into_iter().zip(args.split_off(args.len() - names_len(s, self))).collect();
                let markers = [(SEND, "::Send"), (SYNC, "::Sync")].into_iter().filter(|(bit, _)| s.markers & bit != 0).map(|(_, n)| n.into()).collect();
                return Type::Dyn(Box::new((TraitRef { name, lives: vec![], args, assoc }, 0, markers, Default::default())));
            }
            if s.args.is_empty() { return Type::Named(name) }
            let mut args = list(&s.args);
            if self.is_pointer(t) && self.vars.find(s.args[1]) == NEVER { args[1] = Type::Prim(crate::Prim::Never) }
            return Type::Of(Box::new(crate::Of { name, lives: vec![], args }));
        }
        if is_param(t) {
            let p = self.param(t);
            if p.number_type.is_some() { return Type::Number(Box::new(Len::Param(p.number as u8))) }
            if let Some((of, env, i)) = &p.hidden { return Type::Hidden(Box::new((*of, list(env), *i))) }
            let Some((is, name)) = &p.of else { return Type::Param(p.number as u8) };
            let trait_ = self.sigs.name(is.of);
            let of = TraitRef { name: if is_std(is.of) { format!("::{trait_}").into() } else { trait_.into() }, lives: vec![], args: list(&is.args[1..]), assoc: vec![] };
            return Type::Assoc(Box::new((self.write(is.args[0]), Some(of), name.clone())));
        }
        if let Some(n) = self.number_of(t) { return Type::Number(Box::new(Len::Value(n))) }
        let Some(d) = self.get(t) else { return Type::default() };
        let one = || Box::new(self.write(d.elem));
        match d.kind {
            Kind::Array => Type::Array(Box::new((self.write(d.elem), match self.write(self.len_type(d.len)) { Type::Number(n) => *n, _ => Len::Value(0) }))),
            Kind::Slice => Type::Slice(one()), Kind::Ref => Type::Ref(0, one()), Kind::RefMut => Type::RefMut(0, one()), Kind::Vec => Type::Vec(one()),
            Kind::Str => Type::Str, Kind::RefStr => Type::Ref(0, Box::new(Type::Str)), Kind::String => Type::String, Kind::Fault => Type::Fault(d.len as u8),
            Kind::Tuple => Type::Tuple(list(self.parts_of(d)).into()), Kind::Option => Type::Option(Box::new(self.write(self.parts_of(d)[0]))),
            Kind::Result => Type::Result(Box::new((self.write(self.parts_of(d)[0]), self.write(self.parts_of(d)[1])))),
        }
    }

    /// The same type without variables, if everything in it is known.
    pub fn frozen(&mut self, t: Tv) -> Option<Tv> { self.rebuilt(t, false) }
    /// The same, but with `open` it may still have variables in it, which stay.
    pub fn rebuilt(&mut self, t: Tv, open: bool) -> Option<Tv> {
        let t = self.find(t);
        if is_var(t) { return open.then_some(t) }
        if t < STRUCT { return Some(t) }
        if let Some(s) = self.as_struct(t) {
            if s.args.is_empty() { return Some(t) }
            if self.is_many(&s.args) { return Some(ERR) }
            let (sym, markers) = (s.sym, s.markers);
            let Some(args) = self.rebuilt_parts(open, |tt| &tt.structs[(t - STRUCT) as usize].args)? else { return Some(t) };
            return if markers != 0 { Some(self.object_of(sym, args, markers)) } else { self.with(sym, args).ok() };
        }
        let Some(d) = self.get(t).filter(|_| t < STR) else { return Some(t) };
        if d.kind.is_compound() {
            if self.is_many(self.parts_of(d)) { return Some(ERR) }
            let Some(parts) = self.rebuilt_parts(open, |tt| tt.parts_of(d))? else { return Some(t) };
            return Some(self.compound(d.kind, &parts));
        }
        let elem = self.rebuilt(d.elem, open)?;
        if !open && d.kind == Kind::Array && is_open(d.len) && is_var(d.len as Tv) { return None }
        // The length can come from a variable, which `get` has looked up.
        Some(if elem == d.elem && self.defs[(t - DEF) as usize].len == d.len { t } else { self.def(d.kind, elem, d.len) })
    }

    /// Copy the arguments only when a substitution changes one. Recursing
    /// may grow the type tables, so borrow the original slice anew each time.
    fn rebuilt_parts(&mut self, open: bool, parts: impl Fn(&Self) -> &[Tv]) -> Option<Option<Vec<Tv>>> {
        let mut changed = None;
        for i in 0..parts(self).len() {
            let old = parts(self)[i];
            let new = self.rebuilt(old, open)?;
            if new != old { changed.get_or_insert_with(|| parts(self).to_vec())[i] = new }
        }
        Some(changed)
    }

    /// The same type without variables, where what is still open is what it would be in the end: this
    /// function itself may hide a number that has no type of its own.
    pub fn closed(&mut self, t: Tv) -> Tv {
        if t < VAR { return t }
        if let Some(t) = self.frozen(t) { return t }
        for v in self.vars.0.iter() { v.set(match v.get() { INT => I32, FLOAT => F64, ANY | ANY_NEVER => UNIT, t => t }) }
        self.frozen(t).unwrap_or(UNIT)
    }

    /// The variables of the header are gone when the body is looked at.
    pub fn close_bounds(&mut self) {
        let (mut givens, mut equal) = (std::mem::take(&mut self.givens), std::mem::take(&mut self.equal));
        for is in givens.iter_mut().chain(equal.iter_mut().map(|e| &mut e.0)) { for t in &mut is.args { *t = self.closed(*t) } }
        for e in &mut equal { e.2 = self.closed(e.2) }
        (self.givens, self.equal) = (givens, equal);
        for i in 0..self.params.len() {
            let Some((mut is, name)) = self.params[i].of.clone() else { continue };
            for t in &mut is.args { *t = self.closed(*t) }
            self.params[i].of = Some((is, name));
        }
    }

    // -------------------------------------------- What a function says of its parameters

    /// The types that a header only names, as in `where T::Item: {}` or `T::Item: 'a`, must be there, with all that they ask for themselves.
    #[cold]
    fn nothing_asked(&mut self, sym: SymId, g: &Generics) -> Result<(), Trouble> {
        let all = g.loose.iter().map(|t| (t, true)).chain(g.lasting.iter().map(|l| (&l.0, false)));
        for (t, only) in all.filter(|t| !matches!(t.0, Type::Param(_) | Type::Opaque(_))) {
            let t = self.resolve_unsized(t)?;
            // That there is a `Self::Item` follows from the trait, which would have to be shown first.
            if only && self.trait_sig(sym).is_some() && self.any(&self.vars, t, &|t| is_param(t) && self.param(t).of.as_ref().is_some_and(|o| o.0.of == sym)) {
                return Err(Trouble::Report("unsupported", "in the header of a trait, nothing can be said here of its own types without asking for a trait; leave it out".into(), None));
            }
            if let Some(m) = self.ill_formed(t) { return Err(Trouble::Report("missing-trait", m, None)) }
        }
        Ok(())
    }
    /// The same for a function without type parameters, for which nobody else looks at what stands in the `where`.
    #[cold]
    pub fn where_types(&mut self, sym: SymId, g: &Generics) -> Result<(), Trouble> {
        for b in &g.bounds {
            let t = self.resolve_unsized(&b.ty)?;
            self.trait_ref(t, &b.of)?;
        }
        self.nothing_asked(sym, g)
    }

    /// The type parameters of `sym`, which is checked now, become types of which only the bounds are
    /// known. Gives what is wrong with one of those. `known`: traits that all of them have.
    pub fn enter(&mut self, sym: SymId, known: u16) -> Result<(), Trouble> {
        self.frame.of = Some(sym);
        let Some(g) = self.generics_of(sym) else { return Ok(()) };
        self.frame.bounds = &g.bounds;
        for (i, name) in g.types.iter().enumerate() {
            let name = if name.is_empty() { "impl Trait".into() } else { name.to_string() };
            let number_type = g.type_of(i);
            // In a trait, `Self` can be anything, unless the trait says more.
            let of_trait = i == 0 && !is_std(sym) && g.around.as_ref().is_some_and(|a| a.this == Type::Param(0) && a.of.is_none());
            self.params.push(Param { name, number: i as u32, known: if number_type.is_some() { u16::MAX } else { known }, of: None, hidden: None, lives: 0, number_type, loose: of_trait || g.is_loose(i), bulk: Bulk::ONE });
            self.frame.env.push(PARAM + self.params.len() as u32 - 1);
        }
        // One may need another to be known first, as in `where I::Item: Debug, I: Iterator`.
        let mut left: Vec<usize> = (0..g.bounds.len()).collect();
        while !left.is_empty() {
            let (count, mut wrong) = (left.len(), None);
            left.retain(|&i| match self.bound(&g.bounds[i].ty, &g.bounds[i].of) { Ok(()) => false, Err(e) => { wrong.get_or_insert(e); true } });
            // One that contradicts another is noted all the same, so a second try would find nothing.
            if let Some(clash) = self.contradiction() { return Err(clash) }
            if left.len() == count { return wrong.map_or(Ok(()), Err) }
        }
        // What `T::A: 'a` speaks of must be there too.
        for (t, _) in g.lasting.iter().filter(|l| !matches!(l.0, Type::Param(_) | Type::Opaque(_))) { self.resolve_unsized(t)?; }
        if !self.frame.std && !(g.loose.is_empty() && g.lasting.is_empty()) { self.nothing_asked(sym, g)? }
        // What a trait says of its own types is looked at when something asks for them.
        if let Some(t) = self.trait_sig(sym) && !is_std(sym) {
            for a in t.assoc.iter().filter(|a| a.bounds.len() > 1) {
                let is = Trait { of: sym, args: self.frame.env.clone() };
                self.project(is, &a.name)?;
                if let Some(clash) = self.contradiction() { return Err(clash) }
            }
        }
        Ok(())
    }
    fn bound(&mut self, ty: &Type, of: &TraitRef) -> Result<(), Trouble> {
        let this = self.resolve_unsized(ty)?;
        let (is, assoc) = self.trait_ref(this, of)?;
        self.gives_lives(of, false)?;
        if !self.frame.std && let Some(t) = self.leaves(ty, false) { return Err(t) }
        self.promise(is, assoc)
    }
    /// Does it leave out the lifetimes that the trait has? How many they are.
    pub fn leaves_out(&self, of: &TraitRef) -> Option<usize> {
        if !of.lives.is_empty() || of.is_call() { return None }
        self.trait_sig(self.look_trait(&of.name, self.frame.std)?).map(|t| t.around.gen_.lives.len()).filter(|n| *n > 0)
    }
    /// The same where all of them must be written, as nearly everywhere in a header, also for the types that the trait is given.
    pub fn gives_lives(&self, of: &TraitRef, names: bool) -> Result<(), Trouble> {
        if self.frame.std { return Ok(()) }
        let in_types = || if of.is_call() { None } else { of.parts().find_map(|t| self.leaves(t, names)) };
        self.leaves_out(of).map(|n| unwritten(of, n)).or_else(in_types).map_or(Ok(()), Err)
    }
    /// Take it that something has a trait, and that its associated types are these.
    pub fn promise(&mut self, is: Trait, assoc: Vec<(Box<str>, Tv)>) -> Result<(), Trouble> {
        self.give(is.clone(), 0);
        for (name, t) in assoc {
            let Some(is) = self.declares(&is, &name) else { return Err(no_assoc(self, is.of, &name)) };
            // Two that are written may differ, for something that there cannot be. rustc refuses it if a trait says one.
            if let Some(old) = self.told(&is, &name).filter(|o| !self.same(*o, t)) && self.givens.clone().iter().any(|g| self.asked_for_by(g).into_iter().any(|(s, assoc)| {
                assoc.iter().any(|(n, u)| *n == name && self.same(*u, old)) && self.declares(&s, &name).is_some_and(|s| self.all_same(&s, &is))
            })) { self.clash = Some((name.clone(), old, t)) }
            self.equal.push((is, name, t));
        }
        self.contradiction().map_or(Ok(()), Err)
    }
    /// Two traits say of the same associated type that it is something else.
    fn contradiction(&self) -> Option<Trouble> {
        let (name, a, b) = self.clash.as_ref()?;
        Some(Trouble::Report("type-mismatch", format!("`{name}` cannot be both `{}`, as a trait asks for here, and `{}`", self.show(&self.vars, *a), self.show(&self.vars, *b)), None))
    }
    fn told(&self, is: &Trait, name: &str) -> Option<Tv> { self.equal.iter().find(|e| *e.1 == *name && self.all_same(&e.0, is)).map(|e| e.2) }
    /// Note that something has a trait, and with it those that the trait asks for.
    fn give(&mut self, is: Trait, depth: u32) {
        if self.givens.iter().any(|g| self.all_same(g, &is)) || self.is_over() { return }
        if depth > MAX_DEPTH { return self.goes_on(Over::Trait) }
        let this = self.find(is.args[0]);
        if is_param(this) && instance::is_sized(is.of) { self.params[(this - PARAM) as usize].loose = false }
        if is_param(this) && let Some(k) = instance::known(is.of) { self.params[(this - PARAM) as usize].known |= k.bit() }
        // Without a size, what else the trait asks for could not be read, as in `trait Num: Sized + Mul<Self>`.
        if is_param(this) && self.param(this).loose && self.wants_size(is.of, &mut vec![]) { self.params[(this - PARAM) as usize].loose = false }
        self.givens.push(is.clone());
        for (s, assoc) in self.asked_for_by(&is) {
            self.give(s.clone(), depth + 1);
            for (name, t) in assoc {
                let Some(s) = self.declares(&s, &name) else { continue };
                match self.told(&s, &name) {
                    None => self.equal.push((s, name, t)),
                    Some(old) => if !self.same(old, t) { self.clash = Some((name, old, t)) },
                }
            }
        }
    }
    /// Does the trait, or one that it asks for, ask for `Sized`?
    fn wants_size(&self, of: SymId, seen: &mut Vec<SymId>) -> bool {
        if seen.contains(&of) { return false }
        seen.push(of);
        instance::is_sized(of) || self.trait_sig(of).is_some_and(|t| t.supers.iter().any(|s| self.look_trait(&s.name, is_std(of)).is_some_and(|s| self.wants_size(s, seen))))
    }
    fn all_same(&self, a: &Trait, b: &Trait) -> bool { a.of == b.of && a.args.iter().zip(&b.args).all(|(x, y)| self.same(*x, *y)) }

    pub fn trait_sig(&self, of: SymId) -> Option<&'s TraitSig> { match self.sigs.signature(of) { Some(Sig::Trait(t)) => Some(t), _ => None } }
    pub fn impl_sig(&self, of: SymId) -> Option<&'s ImplSig> { match self.sigs.signature(of) { Some(Sig::Impl(t)) => Some(t), _ => None } }
    /// The traits that something with this one must have too.
    pub fn supers(&mut self, is: &Trait) -> Vec<Trait> { self.asked_for_by(is).into_iter().map(|s| s.0).collect() }
    /// And what it says of their associated types.
    #[allow(clippy::type_complexity)]
    pub fn asked_for_by(&mut self, is: &Trait) -> Vec<(Trait, Vec<(Box<str>, Tv)>)> {
        let Some(sig) = self.trait_sig(is.of) else { return vec![] };
        if sig.supers.is_empty() { return vec![] }
        self.inside(is.of, is.args.clone(), |tt| sig.supers.iter().filter_map(|s| tt.trait_ref(is.args[0], s).ok()).collect())
    }
    /// The trait, this one or one that it asks for, that has a type called `name`.
    pub fn declares(&mut self, is: &Trait, name: &str) -> Option<Trait> {
        let has = |tt: &Self, is: &Trait| tt.trait_sig(is.of).is_some_and(|t| t.assoc.iter().any(|a| &*a.name == name));
        if has(self, is) { return Some(is.clone()) }
        // Several may ask for the same one.
        let (mut seen, mut left) = (vec![], vec![is.clone()]);
        while let Some(is) = left.pop() {
            if self.is_over() || seen.iter().any(|s| self.all_same(s, &is)) { continue }
            if has(self, &is) { return Some(is) }
            left.extend(self.supers(&is).into_iter().rev());
            seen.push(is);
        }
        None
    }

    /// All of them, each once, with the bound `by` that leads there.
    fn declares_every(&mut self, is: Trait, name: &str, by: &TraitRef, all: &mut Vec<(Trait, Option<TraitRef>)>) {
        if let Some(sig) = self.trait_sig(is.of) && sig.supers.is_empty() {
            if !self.is_over() && sig.assoc.iter().any(|a| &*a.name == name) && !all.iter().any(|a| self.all_same(&a.0, &is)) {
                all.push((is, Some(by.clone())));
            }
            return
        }
        let (mut seen, mut left) = (vec![], vec![is]);
        while let Some(is) = left.pop() {
            if self.is_over() || seen.iter().any(|s| self.all_same(s, &is)) { continue }
            if self.trait_sig(is.of).is_some_and(|t| t.assoc.iter().any(|a| &*a.name == name)) && !all.iter().any(|a| self.all_same(&a.0, &is)) { all.push((is.clone(), Some(by.clone()))) }
            left.extend(self.supers(&is).into_iter().rev());
            seen.push(is);
        }
    }
    /// Does the trait have all types that are named for it?
    pub fn declares_all(&mut self, is: &Trait, assoc: &[(Box<str>, Tv)]) -> Result<(), Trouble> {
        for (name, _) in assoc { if self.declares(is, name).is_none() { return Err(no_assoc(self, is.of, name)) } }
        Ok(())
    }

    /// The trait that is written, of `this`, and what it says of associated types.
    #[allow(clippy::type_complexity)]
    pub fn trait_ref(&mut self, this: Tv, t: &TraitRef) -> Result<(Trait, Vec<(Box<str>, Tv)>), Trouble> {
        let (of, sig) = self.trait_named(&t.name)?;
        self.used(of);
        if instance::calls(of).is_some() { self.filled(t)?; }
        // Only the explicit arguments are checked for size here. Leave
        // Self out of that check without copying the argument list.
        let mut args = Vec::with_capacity(1 + t.args.len());
        args.push(ERR);
        self.in_vec += 1;
        let more = t.args.iter().enumerate().try_for_each(|(i, a)| {
            let ty = self.loose_argument(a, sig.around.gen_.type_of(i + 1), "", At::Fn)?;
            args.push(ty);
            Ok::<_, Trouble>(())
        });
        let assoc: Result<Vec<_>, Trouble> = t.assoc.iter().map(|(n, a)| Ok((n.clone(), self.resolve_unsized(a)?))).collect();
        self.in_vec -= 1;
        more?;
        if let Some(t) = self.too_loose(&sig.around.gen_, &args) { return Err(self.no_size(t)) }
        args[0] = this;
        let (lives, given) = (sig.around.gen_.lives.len(), t.lives.len());
        if given != lives && given > 0 && !t.is_call() {
            return Err(Trouble::Report("wrong-count", format!("`{}` has {lives} lifetime parameter{}, but this gives {given}", t.name, if lives == 1 { "" } else { "s" }), None));
        }
        let wants = sig.around.gen_.types.len();
        // In `Add` and the like, what is not written is the type itself.
        while is_std(of) && args.len() < wants {
            if !self.frame.std && is_param(self.find(this)) && self.is_unsized(self.find(this)) && !sig.around.gen_.is_loose(args.len()) { return Err(self.no_size(this)) }
            args.push(this)
        }
        if args.len() != wants {
            let m = format!("`{}` has {} type parameter{}, but this gives {}", t.name, wants - 1, if wants == 2 { "" } else { "s" }, args.len() - 1);
            return Err(Trouble::Report(if args.len() < wants { "missing-type" } else { "wrong-count" }, m, None));
        }
        let (given, lives) = (t.lives.len(), sig.around.gen_.lives.len());
        if given > 0 && given != lives {
            return Err(Trouble::Report("wrong-count", format!("`{}` has {lives} lifetime parameter{}, but this gives {given}", t.name, if lives == 1 { "" } else { "s" }), None));
        }
        Ok((Trait { of, args }, assoc?))
    }
    pub fn is_iterator(&mut self, t: Tv) -> bool {
        let Some((of, _)) = instance::std_item("Iterator") else { return false };
        self.attempt(|tt| !matches!(tt.ask(&Trait { of, args: vec![t] }, 0), Answer::No))
    }
    pub fn trait_named(&self, name: &str) -> Result<(SymId, &'s TraitSig), Trouble> {
        match self.look(name) {
            Some((sym, Sig::Trait(t))) => Ok((sym, t)),
            Some(_) => Err(Trouble::Report("unknown-trait", format!("`{name}` is not a trait"), None)),
            None => {
                if crate::families::is_family(name) { return Err(Trouble::Report("unknown-type", "there is no associated type with these lifetimes here, or more than one; write which trait has it, as in `<T as Trait>::Name<'a>`".into(), None)) }
                if let Some(m) = crate::rust_names::lacking(&self.real(name)) { return Err(Trouble::Report("unsupported", m.into(), None)) }
                // The suggestion must not depend on what the daemon compiled before.
                if name == "ToSocketAddrs" { crate::instance::load_net(); }
                if let (Some((_, Sig::Trait(_))), Some(path)) = (crate::instance::std_item(name), crate::names::item_of(name)) {
                    return Err(Trouble::Report("unknown-trait", format!("there is no trait `{name}` in this file; for that of the library write `{path}`"), Some((name.to_string(), path))));
                }
                let near = crate::suggest(name.as_bytes(), self.sigs.names(|s| matches!(s, Sig::Trait(_))));
                Err(Trouble::Report("unknown-trait", format!("there is no trait `{name}`"), near.map(|n| (name.to_string(), n))))
            }
        }
    }

    // -------------------------------------------- Associated types

    /// `<base as of>::name`, or `base::name`. The base is `written` like this.
    pub fn associated(&mut self, base: Tv, written: &Type, of: Option<&TraitRef>, name: &str) -> Result<Tv, Trouble> {
        let is = self.meant(base, written, of, name)?.0;
        self.project(is, name)
    }
    /// The trait that has the associated type, and how that is written.
    pub fn meant(&mut self, base: Tv, written: &Type, of: Option<&TraitRef>, name: &str) -> Result<(Trait, Option<TraitRef>), Trouble> {
        if let Some(t) = of {
            let is = self.trait_ref(base, t)?.0;
            let found = self.declares(&is, name).ok_or_else(|| no_assoc(self, is.of, name))?;
            if found.of != is.of && t.assoc.is_empty() && !self.frame.std {
                return Err(Trouble::Report("unknown-type", format!("the type `{name}` is not of `{}` itself, but of `{}`, which that asks for; write that one before the `>`", self.sigs.name(is.of), self.show_trait(&found)), None));
            }
            if self.sigs.defaults > 0 && !crate::families::is_family(&t.name) { self.has_lives(&found, name)? }
            return Ok((found, Some(t.clone())));
        }
        // The bounds of the declaration that it is written in say which trait is meant.
        let mut all: Vec<(Trait, Option<TraitRef>)> = vec![];
        for b in self.frame.bounds.iter().filter(|b| b.ty == *written) {
            // They can mention it themselves.
            if self.nest > MAX_DEPTH { self.goes_on(Over::Trait) }
            if self.is_over() { return Err(Trouble::Blocked) }
            self.nest += 1;
            let is = self.trait_ref(base, &b.of);
            self.nest -= 1;
            let (is, from) = (is?.0, all.len());
            self.declares_every(is, name, &b.of, &mut all);
            // Which of all lifetimes it is for, nobody says.
            let each = |t: &TraitRef| !t.is_call() && (t.lives.iter().any(|l| *l >= crate::written::BOUND) || t.args.iter().any(|t| t.lifetimes().iter().any(|l| *l >= crate::written::BOUND)));
            if let Some(a) = all.get(from) && !self.frame.std && each(&b.of) && (!self.trait_sig(a.0.of).is_none_or(|t| t.around.gen_.lives.is_empty()) || a.0.args[1..].iter().any(|t| self.holds(&self.vars, *t))) {
                return Err(Trouble::Report("unsupported", format!("`{name}` may be another type for each lifetime here; write which one is meant, as in `<T as {}<'a>>::{name}`", self.sigs.name(a.0.of)), None));
            }
            if self.frame.std && !all.is_empty() { break }
        }
        if all.is_empty() {
            let list: Vec<Trait> = self.givens.iter().filter(|g| self.same(g.args[0], base)).cloned().collect();
            for g in list { if self.trait_sig(g.of).is_some_and(|t| t.assoc.iter().any(|a| &*a.name == name)) && !all.iter().any(|a| self.all_same(&a.0, &g)) { all.push((g, None)) } }
        }
        if let [a, b, ..] = &all[..] && !self.frame.std {
            return Err(Trouble::Report("ambiguous-type", format!("both `{}` and `{}` have a type `{name}`; write which one is meant, as in `<Type as Trait>::{name}`", self.show_trait(&a.0), self.show_trait(&b.0)), None));
        }
        let found = all.into_iter().next();
        if self.sigs.defaults > 0 && let Some((is, _)) = &found { self.has_lives(is, name)? }
        found.ok_or_else(|| Trouble::Report("unknown-type", format!("`{}` has no associated type `{name}` here; write `<{0} as Trait>::{name}`", self.show(&self.vars, base)), None))
    }
    /// One that has lifetimes of its own cannot be named without them.
    fn has_lives(&self, is: &Trait, name: &str) -> Result<(), Trouble> {
        if !crate::families::is_family(self.sigs.name(is.of)) { return Ok(()) }
        Err(Trouble::Report("wrong-count", format!("the type `{name}` has lifetimes here; write them after it, as in `{name}<'_>`"), None))
    }
    /// What the shared owners and borrow guards of the library lead to.
    pub fn shared_target(&self, t: Tv) -> Option<Tv> {
        let s = self.as_struct(t)?;
        if !instance::is_std(s.sym) { return None }
        match self.sigs.name(s.sym) {
            "Cow" | "Rc" | "Arc" | "MutexGuard" | "RwLockReadGuard" | "RwLockWriteGuard" | "LazyLock" | "Ref" | "RefMut" | "LazyCell" | "PeekMut" | "ManuallyDrop" => s.args.first().map(|t| self.vars.find(*t)),
            _ => None,
        }
    }
    /// Rust can look through this type, but only by calling Deref::deref.
    pub fn custom_deref(&mut self, t: Tv) -> bool {
        if self.as_struct(t).is_none() && !self.may_lead_on(t) || self.boxed(t).is_some() { return false }
        let Some((of, _)) = instance::std_item("Deref") else { return false };
        self.used(of);
        self.attempt(|tt| matches!(tt.ask(&Trait { of, args: vec![t] }, 0), Answer::Yes(_)))
    }

    /// Is it a type of the program, and is there a `Deref` for any of them? Or a parameter that has it by a bound?
    /// Most programs have none, and then this is quick.
    pub fn may_lead_on(&self, t: Tv) -> bool {
        if !self.may_lead() { return false }
        if is_param(t) { return !self.givens.is_empty() && instance::std_item("Deref").is_some_and(|d| self.givens.iter().any(|g| g.of == d.0 && self.same(g.args[0], t))) }
        self.as_struct(t).is_some_and(|s| s.closure.is_none() && !instance::is_std(s.sym)) && self.has_own_deref()
    }
    /// The same for any type.
    #[inline]
    pub fn may_lead(&self) -> bool { !self.givens.is_empty() || self.has_own_deref() }
    #[inline]
    fn has_own_deref(&self) -> bool { *self.leads.get_or_init(|| self.sigs.has_impls() && instance::std_item("Deref").is_some_and(|d| self.sigs.has_own_impl(d.0, self.tests))) }
    /// What the `Deref` of a type of the program leads to.
    pub fn own_target(&mut self, t: Tv) -> Option<Tv> {
        if !self.may_lead_on(t) || !self.custom_deref(t) { return None }
        let is = Trait { of: instance::std_item("Deref")?.0, args: vec![t] };
        self.project(is, "Target").ok().map(|t| self.vars.find(t))
    }
    /// The same, if going on like this comes to an end.
    pub fn custom_target(&mut self, t: Tv) -> Option<Tv> {
        let to = self.own_target(t)?;
        let mut last = to;
        for _ in 0..MOST_TARGETS {
            last = self.last_target(last);
            let Some(next) = self.own_target(last) else { return Some(to) };
            last = next;
        }
        None
    }
    /// What stands behind all references and pointers of the library.
    pub fn last_target(&self, mut t: Tv) -> Tv {
        loop {
            t = self.vars.find(t);
            while let Some(d) = self.get(t).filter(|d| matches!(d.kind, Kind::Ref | Kind::RefMut)) { t = self.vars.find(d.elem) }
            if t == REF_STR { return STR }
            let Some(to) = self.boxed(t).or_else(|| self.shared_target(t)) else { return t };
            t = to;
        }
    }
    /// What the associated type `name` of a trait is.
    pub fn project(&mut self, is: Trait, name: &str) -> Result<Tv, Trouble> {
        if let Some(e) = self.equal.iter().find(|e| *e.1 == *name && self.all_same(&e.0, &is)) { return Ok(e.2) }
        // What it is may be another one, for a type that may be larger.
        let depth = self.nest;
        if depth > MAX_DEPTH { self.goes_on(Over::Trait) }
        if self.is_over() { return Err(Trouble::Blocked) }
        match self.ask(&is, depth) {
            Answer::Yes(why) => {
                self.nest = depth + 1;
                let t = self.projected(&is, name, &why);
                self.nest = depth;
                t
            }
            Answer::Wait => {
                let t = self.new_var();
                self.wants.push(Want { is, assoc: vec![(name.into(), t)], at: self.at, by: None, open: None });
                Ok(t)
            }
            Answer::No => Err(Trouble::Report("missing-trait", self.lacks(&is), None)),
        }
    }
    pub fn lacks(&self, is: &Trait) -> String {
        // A trait of the library alone, which Rust does not have.
        if self.sigs.name(is.of) == "ZeroableUnsigned" { return format!("this needs an unsigned integer, not `{}`", self.show(&self.vars, is.args[0])) }
        if self.sigs.name(is.of) == "HasInside" { return format!("`{}` is no `Cell` and no `RefCell`, so a key of `thread_local!` with it has only `with` and `try_with`", self.show(&self.vars, is.args[0])) }
        format!("`{}` does not implement `{}`", self.show(&self.vars, is.args[0]), self.show_trait(is))
    }
    pub fn show_trait(&self, is: &Trait) -> String {
        let (name, shown) = (crate::names::shown(self.sigs.name(is.of)), |t: &Tv| self.show(&self.vars, *t));
        if instance::calls(is.of).is_some() {
            let args = self.show(&self.vars, is.args[1]);
            return format!("{name}{}", if self.find(is.args[1]) == UNIT { "()" } else { &args }).replace(",)", ")");
        }
        // The usual one is not worth a word.
        if is.args.len() < 2 || is.args.len() == 2 && self.same(is.args[0], is.args[1]) { return name.into() }
        format!("{name}<{}>", is.args[1..].iter().map(shown).collect::<Vec<_>>().join(", "))
    }
    pub fn projected(&mut self, is: &Trait, name: &str, why: &Reason) -> Result<Tv, Trouble> {
        match why {
            Reason::Given => {
                if let Some(e) = self.equal.iter().find(|e| *e.1 == *name && self.all_same(&e.0, is)) { return Ok(e.2) }
                let old = self.params.iter().position(|p| p.of.as_ref().is_some_and(|(q, n)| **n == *name && self.all_same(q, is)));
                if let Some(i) = old { return Ok(PARAM + i as u32) }
                let shown = format!("<{} as {}>::{name}", self.show(&self.vars, is.args[0]), self.show_trait(is));
                let assoc = self.trait_sig(is.of).and_then(|s| s.assoc.iter().find(|a| &*a.name == name));
                // It is kept for longer than the variables that led to it.
                let is = &Trait { of: is.of, args: is.args.iter().map(|a| self.frozen(*a).unwrap_or(*a)).collect() };
                let bulk = self.bulk_of(&is.args).unwrap_or_else(|| { self.goes_on(Over::Type); Bulk::ONE });
                if assoc.is_some_and(|a| a.lives.contains(&crate::written::STATIC)) && self.follows_whole(is.args[0]) { self.hides = true }
                self.params.push(Param { name: shown, number: NO_NUMBER, known: 0, of: Some((is.clone(), name.into())), hidden: None, lives: 0, number_type: None, loose: assoc.is_some_and(|a| a.loose), bulk });
                let t = PARAM + self.params.len() as u32 - 1;
                let bounds = assoc.map_or(&[][..], |a| &a.bounds);
                self.inside(is.of, is.args.clone(), |tt| for b in bounds {
                    let Ok((b, assoc)) = tt.trait_ref(t, b) else { continue };
                    // A bound can say what another one is, which can in turn have bounds.
                    if tt.params.len() < 200 { tt.give(b.clone(), 0) }
                    for (n, u) in assoc { if let Some(b) = tt.declares(&b, &n) { tt.equal.push((b, n, u)) } }
                });
                Ok(t)
            }
            Reason::Impl(sym, env) => {
                let found = self.impl_sig(*sym).and_then(|s| s.assoc.iter().find(|a| *a.0 == *name));
                let Some((_, t)) = found else { return Err(Trouble::Blocked) };
                self.once(is, name, |tt| tt.inside(*sym, env.clone(), |tt| tt.resolve_unsized(t)))
            }
            Reason::Built if let Some(t) = self.object_assoc(is, name) => Ok(t),
            // Only calls and operators have a type here, that of the result.
            Reason::Built if instance::calls(is.of).is_some() && let Some(d) = self.get(self.find(is.args[0])).filter(|d| matches!(d.kind, Kind::Ref | Kind::RefMut)) =>
                self.project(Trait { of: is.of, args: vec![d.elem, is.args[1]] }, name),
            Reason::Built if instance::calls(is.of).is_some() && let Some(to) = self.boxed(self.find(is.args[0])) => self.project(Trait { of: is.of, args: vec![to, is.args[1]] }, name),
            Reason::Built => self.called_as(is.args[0]).map(|c| c.1).or_else(|| instance::operator(is.of).map(|_| {
                let t = self.find(is.args[0]);
                match self.get(t) { Some(d) if d.kind == Kind::Ref => d.elem, _ => t }
            })).ok_or(Trouble::Blocked),
        }
    }

    // -------------------------------------------- Answers

    /// Try something without leaving a trace in the types.
    pub fn attempt<R>(&mut self, f: impl FnOnce(&mut Self) -> R) -> R {
        let mut r = None;
        self.trial(|tt| { r = Some(f(tt)); None::<()> });
        r.unwrap()
    }
    /// Make two types equal if they can be, and otherwise change nothing.
    pub fn fits_type(&mut self, a: Tv, b: Tv) -> bool { self.trial(|tt| tt.unify(a, b).then_some(())).is_some() }
    /// The iterator in a `Fuse`.
    pub fn fuse_of(&self, t: Tv) -> Option<Tv> { self.as_struct(t).filter(|s| is_std(s.sym) && self.sigs.name(s.sym) == "Fuse").map(|s| s.args[0]) }
    /// The bit of `kind_of` that says that this is a `Fuse` of a `FusedIterator`: Rust's keeps such a one when it has ended.
    pub fn fused(&mut self, t: Tv) -> u64 {
        let Some(of) = self.fuse_of(self.find(t)) else { return 0 };
        // To ask takes long, and of these nobody sees whether they are kept, unless something happens when they go away.
        if self.ends_plainly(&self.vars, of) && !self.observable_drop(&self.vars, of) { return 0 }
        let Some((sym, _)) = instance::std_item("FusedIterator") else { return 0 };
        (self.attempt(|tt| matches!(tt.ask(&Trait { of: sym, args: vec![of] }, 0), Answer::Yes(_))) as u64) << 19
    }
    /// What the parameters of a block may stand for, and for which type it then is.
    pub fn opened(&mut self, sym: SymId, around: &crate::written::Around) -> Option<(Vec<Tv>, Tv)> {
        let env: Vec<Tv> = around.gen_.types.iter().map(|_| self.new_var()).collect();
        let this = self.inside(sym, env.clone(), |tt| tt.resolve_unsized(&around.this)).ok()?;
        Some((env, this))
    }
    /// Why this function cannot be there: another one of its name is for the same type.
    pub fn has_twin(&mut self, sym: SymId) -> Option<String> {
        let sigs = self.sigs;
        let name = sigs.name(sym);
        let (of, _) = name.rsplit_once(crate::modules::IN)?;
        let around = |s: SymId| sigs.signature(s).and_then(crate::block_of);
        let own = around(sym)?;
        let first = sigs.lookup(of)?.0;
        for (s, a) in around(first).map(|a| (first, a)).into_iter().chain(sigs.twins(of)).take_while(|t| t.0 != sym) {
            let same = self.attempt(|tt| match (tt.opened(sym, own), tt.opened(s, a)) { (Some(x), Some(y)) => tt.unify(x.1, y.1), _ => false });
            if same { return Some(format!("`{of}` is defined more than once: this block and one before it can be for the same type")) }
        }
        None
    }
    /// Do something that leaves no trace in the types if it fails.
    fn trial<R>(&mut self, f: impl FnOnce(&mut Self) -> Option<R>) -> Option<R> {
        let mut old = crate::list::List::with_room(self.vars.0.len());
        old.extend(self.vars.0.iter().map(|c| c.get()));
        let (wants, copied, params, givens, equal, found, made) = (self.wants.len(), self.copied.len(), self.params.len(), self.givens.len(), self.equal.len(), (self.found.len(), self.vars.1.len(), self.named.len()), self.made());
        let (structs, later) = (self.structs.len(), self.later.len());
        let changes = self.changes.get();
        let r = f(self);
        if r.is_some() { return r }
        self.changes.set(changes);
        self.params.truncate(params);
        self.givens.truncate(givens);
        self.equal.truncate(equal);
        self.found.truncate(found.0);
        self.found_index.get_mut().cut(found.0);
        self.vars.1.truncate(found.1);
        self.named.truncate(found.2);
        self.named_index.get_mut().cut(found.2);
        // What is left of them must not be taken for the types of the variables that get these numbers next.
        // This comes before those go, as a type can ask them for its length.
        for i in structs..self.structs.len() { if self.structs[i].args.iter().any(|a| self.mentions_var(*a)) { self.structs[i].args.fill(ERR); self.renamed(i) } }
        self.vars.0.truncate(old.len());
        for (c, v) in self.vars.0.iter().zip(old.iter().copied()) { c.set(v) }
        self.wants.truncate(wants);
        self.copied.truncate(copied);
        self.unmake(made);
        self.later.truncate(later);
        None
    }

    /// Has a type this trait by an `impl` whose bounds say more than `T: Clone`? `has` does not know that.
    pub fn finds(&mut self, t: Tv, k: Known) -> bool {
        if self.has(&self.vars, t, k) || self.has_after_all(t, k, 0) { return true }
        if let Some(d) = self.get(t) {
            let parts = match d.kind { Kind::Vec | Kind::Array => vec![d.elem], d if d.is_compound() => self.parts(t, d).to_vec(), _ => return false };
            return !matches!(k, Known::Copy | Known::Display) && parts.into_iter().all(|p| self.finds(p, k));
        }
        let args = vec![t; 1 + matches!(k, Known::PartialEq | Known::PartialOrd) as usize];
        self.attempt(|tt| matches!(tt.ask(&Trait { of: instance::known_sym(k as usize), args }, 0), Answer::Yes(_)))
    }
    /// The same for what has it if its parts do. What is found of them is in `found` then, where `has` sees it.
    fn has_after_all(&mut self, t: Tv, k: Known, depth: u32) -> bool {
        let is = |p: Tv| Trait { of: instance::known_sym(k as usize), args: vec![p; 1 + matches!(k, Known::PartialEq | Known::PartialOrd) as usize] };
        // A bound may say it of the whole, as in `where Vec<T>: Debug`.
        if self.givens.iter().any(|g| self.all_same(g, &is(t))) { return true }
        let list = std::cell::RefCell::new(vec![]);
        self.any(&self.vars, t, &|p| { if self.as_struct(p).is_some_and(|s| s.special & k.bit() != 0) { list.borrow_mut().push(p) } false });
        let mut list = list.into_inner();
        if list.is_empty() { return false }
        // The inner ones first, for the others may ask for them.
        list.reverse();
        for p in list {
            if self.same(p, t) && depth > 0 || self.has(&self.vars, p, k) { continue }
            if !self.attempt(|tt| matches!(tt.ask(&is(p), depth + 1), Answer::Yes(_))) { return false }
            // This time it stays in `found`.
            self.ask(&is(p), depth + 1);
        }
        self.has(&self.vars, t, k)
    }
    /// While probing eq/ne on a reference, the other operand is still
    /// unknown. Either the referent can compare or an impl applies directly
    /// to the reference. An impl for an unrelated reference does not count.
    pub(crate) fn reference_can_compare(&mut self, is: &Trait, to: Tv) -> bool {
        let inner = Trait { of: is.of, args: vec![to, is.args[1]] };
        if !matches!(self.attempt(|tt| tt.ask(&inner, 0)), Answer::No) { return true }
        self.sigs.impls_for(is.of, self.tests, self.impl_owner(is.args[0]), self.heads(&is.args))
            .any(|sym| self.may_fit(sym, is) && self.attempt(|tt| tt.fit(sym, is, 0, true).is_some()))
    }

    /// Can a comparison written in the program also apply? Probe its
    /// bounds without committing a type for the right operand.
    pub(crate) fn other_comparison(&mut self, is: &Trait) -> bool {
        self.sigs.impls_for(is.of, self.tests, self.impl_owner(is.args[0]), self.heads(&is.args))
            .any(|sym| !is_std(sym) && self.may_fit(sym, is) && self.attempt(|tt| tt.fit(sym, is, 0, true).is_some()))
    }

    /// Has a type this trait? If only one way fits, what that says of the open types is taken over.
    pub fn ask(&mut self, is: &Trait, depth: u32) -> Answer {
        if depth > MAX_DEPTH { self.goes_on(Over::Trait) }
        if self.is_over() { return Answer::No }
        let this = self.find(is.args[0]);
        let wrong = |t: Tv| { let mut t = self.find(t); while t >= DEF && self.is_ref(t) && let Some(d) = self.get(t) { t = self.find(d.elem) } t == ERR };
        if is.args.iter().any(|a| wrong(*a)) { return Answer::Yes(Reason::Built) }
        // Bounds win over implementations.
        if self.givens.iter().any(|g| self.all_same(g, is)) { return Answer::Yes(Reason::Given) }
        if self.is_unknown(this) { return Answer::Wait }
        if self.is_object(this) && let Some(have) = self.object_traits(this).into_iter().find(|t| t.of == is.of) {
            return if have.args.iter().zip(&is.args).all(|(a, b)| self.unify(*a, *b)) { Answer::Yes(Reason::Built) } else { Answer::No };
        }
        let marker = self.auto_trait(is.of);
        if marker != 0 { return self.auto_answer(this, marker) }
        // The library asks `kind_of` before it does what only types with a size can.
        if instance::is_sized(is.of) { return if self.is_unsized(this) && !(self.frame.std && is_param(this)) { Answer::No } else { Answer::Yes(Reason::Built) } }
        // With `where &'a C: Trait`, rustc takes a `&` to something still open for a `&C` before it looks at any `impl`.
        let open = this >= STRUCT && !self.givens.is_empty() && self.any(&self.vars, this, &is_var);
        let fitting: Vec<Trait> = self.givens.iter().filter(|g| g.of == is.of && (open || self.same(g.args[0], this))).cloned().collect();
        let mut fitting: Vec<Trait> = fitting.into_iter().filter(|g| self.attempt(|tt| g.args.iter().zip(&is.args).all(|(a, b)| tt.unify(*a, *b)))).collect();
        // Two calls of one function that hides its result can turn out to give the same type, which then has all of it twice.
        if fitting.len() > 1 { let mut i = 0; while i < fitting.len() { if fitting[..i].iter().any(|g| self.all_same(g, &fitting[i])) { fitting.remove(i); } else { i += 1 } } }
        match &fitting[..] {
            [] => {}
            [g] => { for (a, b) in g.args.iter().zip(&is.args) { self.unify(*a, *b); } return Answer::Yes(Reason::Given) }
            _ => return Answer::Wait,
        }
        if let Some(kind) = instance::calls(is.of) {
            let Some((to, least)) = self.called_through(this, kind) else { return self.callable(this, is.args[1], kind) };
            let of = instance::calls_sym(least);
            return match self.ask(&Trait { of, args: vec![to, is.args[1]] }, depth + 1) { Answer::Yes(_) => Answer::Yes(Reason::Built), a => a };
        }
        let known = instance::known(is.of);
        // Of a number whose type is open, rustc cannot tell yet with what it is compared.
        if known.is_some() && is.args.len() == 2 && is_var(this) && self.is_unknown(self.find(is.args[1])) { return Answer::Wait }
        // For an order between references the referent decides. Keep the
        // expected type for coercions such as (&&x).lt(&&&y) only when
        // that same type is the one answer. Probe with the open variable
        // and undo the probe before using it for the whole reference.
        let several = this >= DEF && match known {
            Some(Known::PartialEq) => true,
            Some(Known::PartialOrd) if self.is_ref(this) && self.is_unknown(self.find(is.args[1])) => {
                let inner = self.find(self.get(this).unwrap().elem);
                let rhs = is.args[1];
                self.attempt(|tt| {
                    let ask = Trait { of: is.of, args: vec![inner, rhs] };
                    match tt.ask(&ask, depth + 1) {
                        // An absent comparison must not hide a method of
                        // the same name. Check the reference's own impls below.
                        Answer::No => false,
                        // An unsuffixed number also waits for its width. That
                        // alone does not give it another type to compare with.
                        Answer::Wait if tt.is_int(inner) || tt.is_float(inner) => tt.other_comparison(&ask),
                        Answer::Wait => true,
                        Answer::Yes(_) => !tt.same(inner, rhs),
                    }
                })
            }
            _ => false,
        };
        // Most types are only compared with themselves.
        if let Some(k) = known && is.args.len() == 2 && self.is_unknown(self.find(is.args[1])) && !several {
            let derived = self.as_struct(this).is_none_or(|s| self.derives(s, k)) && self.has(&self.vars, this, k);
            if derived {
                if !self.sigs.impls_for(is.of, self.tests, self.impl_owner(this), self.heads(&is.args)).any(|i| self.may_fit(i, is)) {
                    self.unify(this, is.args[1]);
                } else {
                    // A built-in or derived comparison is still a candidate.
                    // Let the right operand decide which comparison to use.
                    return Answer::Wait;
                }
            }
        }
        if let Some(Known::PartialEq | Known::PartialOrd) = known {
            // References are compared by what they lead to, and numbers with their own type.
            let other = self.find(is.args[1]);
            // For these there is only one `impl`, which compares two of the same type. A number in one may be open.
            if let (Some(a), Some(b)) = (self.get(this), self.get(other)) && a.kind == b.kind && matches!(a.kind, Kind::Tuple | Kind::Option | Kind::Result) && !self.unify(this, other) { return Answer::No }
            if self.is_int(this) && self.is_int(other) || self.is_float(this) && self.is_float(other) { return if self.unify(this, other) { Answer::Yes(Reason::Built) } else { Answer::No } }
            if let (Some(a), Some(b)) = (self.get(this), self.get(other)) && a.kind == b.kind && self.is_ref(this) && !self.same(this, other) {
                return match self.ask(&Trait { of: is.of, args: vec![a.elem, b.elem] }, depth + 1) { Answer::Yes(_) => Answer::Yes(Reason::Built), a => a };
            }
        }
        // Lists of numbers, some of which may be open.
        if several && let (Some(a), Some(b)) = (self.get(this), self.get(self.find(is.args[1]))) && a.kind == b.kind && matches!(a.kind, Kind::Vec | Kind::Array | Kind::Slice) && !self.same(this, is.args[1])
            && ![this, is.args[1]].iter().any(|t| self.any(&self.vars, *t, &|t| self.is_unknown(t))) && self.fits_type(this, is.args[1]) { self.unify(this, is.args[1]); }
        if several && self.is_unknown(self.find(is.args[1])) { return Answer::Wait }
        if let Some(k) = known && (is.args.len() == 1 || self.same(this, is.args[1])) {
            // Its `impl` may be for one type only.
            if self.is_open(this) && self.as_struct(this).is_none_or(|s| is_std(s.sym) || self.derives(s, k)) { return Answer::Wait }
            if k == Known::Default && this < STRUCT { return Answer::Yes(Reason::Built) }
            let derived = self.as_struct(this).map_or(!self.is_ref(this) || !self.sigs.has_ref_impl(k, self.tests) || !self.written(&self.vars, this, k), |s| self.derives(s, k) || matches!(k, Known::Copy | Known::Clone) && self.is_pointer(this));
            if derived { return if if k == Known::Default { self.is_default(&self.vars, this) } else { self.has(&self.vars, this, k) || self.has_after_all(this, k, depth + 1) } { Answer::Yes(Reason::Built) } else { Answer::No } }
        }
        if let Some(Known::PartialEq | Known::PartialOrd) = known && self.as_struct(this).is_none() && self.compares(this, is.args[1]) {
            return Answer::Yes(Reason::Built);
        }
        if let Some(op) = instance::operator(is.of) {
            if this < STRUCT && op < 20 && self.is_unknown(self.find(is.args[1])) { return Answer::Wait }
            if let Some(d) = self.get(this).filter(|d| d.kind == Kind::Ref) && self.is_unknown(self.find(d.elem)) { return Answer::Wait }
            if self.computes(op, is) { return Answer::Yes(Reason::Built) }
        }
        // An `impl` that was found once stays the one when more is known of the types. Without
        // this, a chain of iterators would be looked through again and again for each part of it.
        if let Some(why) = self.found_before(is) { return Answer::Yes(why) }
        let mut fits: Vec<SymId> = self.sigs.impls_for(is.of, self.tests, self.impl_owner(this), self.heads(&is.args)).filter(|s| self.may_fit(*s, is)).collect();
        if fits.len() > 1 { fits.retain(|s| self.attempt(|tt| tt.fit(*s, is, depth, false).is_some())) }
        if let [one] = fits[..] {
            if let Some(env) = self.trial(|tt| tt.fit(one, is, depth, true)) {
                let mut all = |list: &[Tv]| list.iter().map(|t| self.frozen(*t)).collect::<Option<Vec<Tv>>>();
                // The one place where an `impl` is chosen, so nobody else has to say that it was used.
                let kept = (all(&is.args), all(&env));
                self.used(one);
                match kept {
                    (Some(args), Some(env)) => self.found.push((Trait { of: is.of, args }, Reason::Impl(one, env))),
                    _ => self.vars.1.push((is.clone(), Reason::Impl(one, env.clone()))),
                }
                return Answer::Yes(Reason::Impl(one, env));
            }
            fits.clear();
        }
        match fits[..] {
            [] => {
                if let Some(Known::PartialEq | Known::PartialOrd) = known && self.as_struct(this).is_none() && self.compares(this, is.args[1]) { return Answer::Yes(Reason::Built) }
                Answer::No
            }
            _ => Answer::Wait,
        }
    }
    /// Has the language this operator for these types? Then they are equal but for the `&` that both
    /// sides may have.
    fn computes(&mut self, op: usize, is: &Trait) -> bool {
        let value = |tt: &Self, t: Tv| { let t = tt.find(t); match tt.get(t) { Some(d) if d.kind == Kind::Ref => tt.find(d.elem), _ => t } };
        let assigns = (10..20).contains(&op);
        let a = if assigns { self.find(is.args[0]) } else { value(self, is.args[0]) };
        let (int, float) = (self.is_int(a), self.is_float(a));
        if op >= 20 { return if op == 20 { float || int && !(a < PRIMS && !limit128(a).1) } else { int || a == BOOL } }
        let b = value(self, is.args[1]);
        if a == STRING && op % 10 == 0 { return self.find(is.args[1]) == REF_STR }
        match op % 10 {
            8 | 9 => int && self.is_int(b),
            k => (int || float && k < 5 || a == BOOL && k >= 5) && (self.is_int(b) || self.is_float(b) || b == BOOL) && self.unify(a, b),
        }
    }
    /// Does the language compare values of these two different types?
    fn compares(&self, a: Tv, b: Tv) -> bool {
        let text = |t| matches!(self.kind(self.find(t)), Some(Kind::Str | Kind::RefStr | Kind::String));
        text(a) && text(b) && (self.find(a) == STRING || self.find(b) == STRING)
    }
    fn impl_owner_flat(&self, t: Tv) -> u32 {
        if t == REF_STR { return 256 + Kind::Ref as u32; }
        if let Some(k) = self.kind(t) { return 256 + k as u32; }
        if t < STRUCT { return t + 1; }
        self.as_struct(t).filter(|s| is_std(s.sym)).map_or(0, |s| s.sym.0)
    }
    /// None admits every candidate. A known non-struct cannot match a named struct.
    fn impl_owner(&self, t: Tv) -> Option<SymId> {
        let t = self.find(t);
        if is_var(t) { return None; }
        // Keep in step with pre::impl_tag. User symbols cannot be
        // receivers of concrete library implementations.
        if t == REF_STR { return Some(SymId(crate::pre::REF_TAG | (256 + Kind::Str as u32))); }
        if let Some(d) = self.get(t) && matches!(d.kind, Kind::Ref | Kind::RefMut) {
            let elem = self.find(d.elem);
            if is_var(elem) { return None; }
            let bit = if d.kind == Kind::Ref { crate::pre::REF_TAG } else { crate::pre::REF_MUT_TAG };
            return Some(SymId(bit | self.impl_owner_flat(elem)));
        }
        Some(SymId(self.impl_owner_flat(t)))
    }
    /// The same where a parameter stands for any type.
    pub(crate) fn only_owner(&self, is: &Trait) -> Option<SymId> { if self.heads(&is.args)[0] == instance::ANY_HEAD { None } else { self.impl_owner(is.args[0]) } }
    /// What `impls_for` goes by.
    pub(crate) fn heads(&self, args: &[Tv]) -> instance::Heads { [0, 1].map(|i| args.get(i).map_or(instance::ANY_HEAD, |t| self.head(self.find(*t)))) }
    fn head(&self, t: Tv) -> u64 {
        use instance::{ANY_HEAD, HeadOf, head};
        if t < PRIMS { return head(HeadOf::Prim, t) }
        if is_var(t) || is_param(t) || t == ERR { return ANY_HEAD }
        if let Some(s) = self.as_struct(t) { return if s.object { head(HeadOf::Object, 0) } else if s.closure.is_some() { head(HeadOf::Closure, 0) } else { head(HeadOf::Struct, s.sym.0) } }
        // `&T` may still become a `&str`.
        self.kind(t).filter(|k| *k != Kind::Ref).map_or(ANY_HEAD, |k| head(HeadOf::Kind, k as u32))
    }
    /// Could it be this one, going by the first name in its type?
    fn may_fit(&self, sym: SymId, is: &Trait) -> bool {
        let Some(sig) = self.impl_sig(sym) else { return false };
        self.head_fits(sym, &sig.around.this, is.args[0]) && sig.of.args.iter().zip(&is.args[1..]).all(|(t, v)| self.head_fits(sym, t, *v))
    }
    /// Could it be this type? Behind a `&`, that counts for what it leads to.
    fn head_fits(&self, sym: SymId, t: &Type, v: Tv) -> bool {
        let named = |n: &str, v: Tv| {
            // This is asked for many of the library, of which every name is one thing.
            if is_std(sym) && !instance::ALIASES.contains(&n) { return self.as_struct(v).is_some_and(|s| is_std(s.sym) && instance::std_name(s.sym) == n) }
            match self.sigs.look(n, is_std(sym)) {
                Some((of, Sig::Struct(_))) => self.as_struct(v).is_some_and(|s| s.sym == of),
                found => found.is_some(),
            }
        };
        let v = self.find(v);
        if is_var(v) { return !self.is_int(v) && !self.is_float(v) || matches!(t, Type::Param(_) | Type::Prim(_)) }
        match t {
            Type::Param(_) | Type::Assoc(_) => true,
            Type::Prim(p) => *p as Tv == v,
            Type::Named(n) => named(n, v),
            Type::Of(o) => named(&o.name, v),
            Type::Dyn(of) => self.as_struct(v).is_some_and(|s| s.object && Some(s.markers) == self.marker_bits(&of.2, is_std(sym)) && self.look_trait(&of.0.name, is_std(sym)) == Some(s.sym)),
            Type::Pointer(_) => self.is_pointer(v),
            Type::Ref(_, t) if **t == Type::Str => v == REF_STR || self.get(v).is_some_and(|d| d.kind == Kind::Ref && { let t = self.find(d.elem); t == STR || self.is_unknown(t) }),
            Type::Ref(_, t) if v == REF_STR => matches!(**t, Type::Param(_)),
            Type::Ref(_, t) if self.kind(v) == Some(Kind::Ref) => self.get(v).is_some_and(|d| self.head_fits(sym, t, d.elem)),
            t => self.kind(v) == Some(match t {
                Type::Vec(_) => Kind::Vec, Type::Array(_) => Kind::Array, Type::Slice(_) => Kind::Slice, Type::Ref(..) => Kind::Ref, Type::RefMut(..) => Kind::RefMut,
                Type::String => Kind::String, Type::Str => Kind::Str, Type::Option(_) => Kind::Option, Type::Result(_) => Kind::Result, Type::Fault(_) => Kind::Fault,
                _ => Kind::Tuple,
            }),
        }
    }
    /// Make an implementation and what is asked for equal, and see that the bounds hold. `keep`:
    /// those that nobody can tell yet are left to be asked again.
    fn fit(&mut self, sym: SymId, is: &Trait, depth: u32, keep: bool) -> Option<Vec<Tv>> {
        let sig = self.impl_sig(sym)?;
        if depth == 0 { self.tried.set(0) }
        self.tried.set(self.tried.get() + 1);
        if self.tried.get() > MAX_TRIED { self.goes_on(Over::Trait); return None }
        let outer = std::mem::replace(&mut self.nest, depth + 1);
        let env: Vec<Tv> = sig.around.gen_.types.iter().map(|_| self.new_var()).collect();
        let fine = self.inside(sym, env.clone(), |tt| {
            let Ok(this) = tt.resolve_unsized(&sig.around.this) else { return false };
            if !tt.unify(this, is.args[0]) { return false }
            let Ok((of, _)) = tt.trait_ref(this, &sig.of) else { return false };
            of.args.iter().zip(&is.args).all(|(a, b)| tt.unify(*a, *b)) && tt.too_loose(&sig.around.gen_, &env).is_none() && tt.bounds_hold(&sig.around.gen_, depth + 1, keep)
        });
        self.nest = outer;
        fine.then_some(env)
    }
    /// Do the bounds of a declaration hold for the types in the frame?
    fn bounds_hold(&mut self, g: &Generics, depth: u32, keep: bool) -> bool {
        for b in &g.bounds {
            let Ok(this) = self.resolve_unsized(&b.ty) else { return false };
            let Ok((is, assoc)) = self.trait_ref(this, &b.of) else { return false };
            let want = Want { is, assoc, at: self.at, by: None, open: None };
            match self.satisfy(&want, depth) { Answer::Yes(_) => {} Answer::No => return false, Answer::Wait => if keep { self.wants.push(want) } }
        }
        true
    }
    /// Ask for what is wanted, and make the associated types equal.
    pub fn satisfy(&mut self, want: &Want, depth: u32) -> Answer {
        let answer = self.ask(&want.is, depth);
        if let Answer::Yes(why) = &answer {
            if !self.closures.is_empty() && (matches!(instance::known(want.is.of), Some(Known::Clone | Known::Copy)) || self.auto_trait(want.is.of) != 0)
                && self.has_new_closure(want.is.args[0]) { self.copied.push((want.is.args[0], want.is.of, want.at)) }
            for (name, t) in &want.assoc {
                let Some(is) = self.declares(&want.is, name) else { return Answer::No };
                let found = if is.of == want.is.of { self.projected(&is, name, why) } else { self.project(is, name) };
                let Ok(found) = found else { return Answer::No };
                if !self.unify(found, *t) { return Answer::No }
            }
        }
        answer
    }
    /// What is open in the types that this is about, if the answer depends on nothing else that may change.
    pub fn open_in(&self, is: &Trait) -> Option<Box<[(Tv, Tv)]>> {
        const MOST: usize = 16;
        let mut all = Vec::new();
        for a in &is.args {
            let list = std::cell::RefCell::new(&mut all);
            // What closures take and hidden types stand for is not among their parts.
            if self.any(&self.vars, *a, &|t| {
                let t = self.find(t);
                if is_var(t) { list.borrow_mut().push((t, self.vars.state(t))); }
                is_param(t) && (self.param(t).of.is_some() || self.param(t).hidden.is_some()) || self.as_struct(t).is_some_and(|s| s.closure.is_some()) || list.borrow().len() > MOST
            }) { return None }
        }
        (!all.is_empty()).then(|| all.into())
    }
    /// Would the same answer be given as when it was last asked?
    pub fn still_waits(&self, w: &Want) -> bool {
        w.open.as_ref().is_some_and(|open| !self.is_over() && open.iter().all(|(v, state)| self.find(*v) == *v && self.vars.state(*v) == *state))
    }
    /// Is there a closure in it of which it is not known yet what it keeps?
    pub fn has_new_closure(&self, t: Tv) -> bool {
        self.any(&self.vars, t, &|t| self.as_struct(t).is_some_and(|s| s.closure.is_some_and(|c| self.closures[c as usize].kind.is_none()) || s.args.iter().any(|a| self.has_new_closure(*a))))
    }
    /// Is a struct's trait the derived one, or missing, so that no `impl` says more?
    pub(crate) fn derives(&self, s: &Struct, k: Known) -> bool {
        if instance::is_made(s.sym) || s.sym == instance::pointer_sym() && matches!(k, Known::Clone | Known::Copy) { return true }
        matches!(self.sigs.signature(s.sym), Some(Sig::Struct(d)) if d.derives & k.bit() != 0)
    }

    /// The function that a call of `of` with these types is about: another one if that is a function
    /// of a trait, and one that is made for them if there are any. None if that is too much.
    pub fn chosen(&mut self, of: SymId, env: &[Tv]) -> Option<SymId> {
        let (of, env) = self.choice(of, env)?;
        self.made_for(of, &env)
    }
    /// For a function of a trait whose result hides something, that of the `impl` if the type is known: rustc knows then what
    /// this one says.
    pub fn direct(&mut self, of: SymId, env: &[Tv]) -> Option<(SymId, Vec<Tv>)> {
        if self.generics_of(of).is_none_or(|g| g.opaque.is_empty()) { return None }
        let this = self.find(self.trait_of(of, env)?.0.args[0]);
        if is_var(this) || is_param(this) { return None }
        let (f, env) = self.choice(of, env)?;
        if f == of { return None }
        self.used(of);
        self.used(f);
        Some((f, env))
    }
    /// The function itself, and what its type parameters stand for.
    pub fn choice(&mut self, of: SymId, env: &[Tv]) -> Option<(SymId, Vec<Tv>)> {
        let (mut of, mut env) = (of, env.to_vec());
        if let Some((is, method)) = self.trait_of(of, &env) {
            let own = env.split_off(is.args.len());
            // What is still asked around here has nothing to do with this.
            let before = self.wants.len();
            let why = match self.ask(&is, 0) { Answer::Yes(why) => why, _ => return None };
            while self.wants.len() > before && let Some(w) = self.wants.pop() { if let Answer::No = self.satisfy(&w, 0) { return None } }
            match why {
                Reason::Impl(sym, around) => {
                    if let Some((f, _)) = self.sigs.look(&format!("{}{}::{method}", if is_std(sym) { "::" } else { "" }, self.sigs.name(sym)), false) {
                        if !self.sigs.fits(sym) { self.blocked = true; return None }
                        (of, env) = (f, around);
                    }
                }
                Reason::Built if is_std(of) && self.sigs.name(of) == "Clone::clone_from" => {
                    let this = self.find(is.args[0]);
                    let helper = match self.get(this) {
                        Some(d) if d.kind == Kind::Vec => Some(("vec_clone_from", vec![d.elem])),
                        Some(d) if d.kind == Kind::String => Some(("string_clone_from", vec![])),
                        Some(d) if d.kind == Kind::Option => Some(("option_clone_from", self.parts_of(d).to_vec())),
                        Some(d) if d.kind == Kind::Result => Some(("result_clone_from", self.parts_of(d).to_vec())),
                        Some(d) if d.kind == Kind::Array => Some(("array_clone_from", vec![d.elem, self.len_type(d.len)])),
                        _ => None,
                    };
                    if let Some((name, args)) = helper && let Some((f, _)) = self.sigs.look(&format!("::{name}"), true) {
                        (of, env) = (f, args);
                    }
                }
                _ if method == "clamp" && is.of == instance::known_sym(Known::Ord as usize)
                    && let t = self.vars.settle(is.args[0]) && (crate::types::is_int_ty(t) || t == CHAR)
                    && let Some((f, _)) = instance::std_item(&format!("{}::clamp", crate::item::prim_name(t))) => {
                    (of, env) = (f, vec![]);
                }
                _ => {}
            }
            env.extend(own);
        }
        Some((of, env))
    }
    pub fn made_for(&self, of: SymId, env: &[Tv]) -> Option<SymId> {
        if env.is_empty() && self.sigs.function(of).is_none_or(|f| f.body.is_none()) { return Some(of) }
        let args: Vec<Type> = env.iter().map(|t| self.write(*t)).collect();
        if args.iter().any(|a| a.nodes() > MAX_NODES) { return None }
        let (made, levels) = self.sigs.make_deep(Made::Copy { of, args });
        // Those that are not deep cannot have many.
        (levels <= MAX_DEPTH && (levels < 8 || env.iter().all(|t| self.slots(&self.vars, *t) <= MAX_SLOTS))).then_some(made)
    }
    /// Do so many types stand in each other in those that this is asked for, that this can be why there is no such function?
    #[cold]
    pub fn is_deep(&self, of: SymId, env: &[Tv]) -> bool { self.sigs.make_deep(Made::Copy { of, args: env.iter().map(|t| self.write(*t)).collect() }).1 >= MAX_DEPTH }
    /// If this is a function of a trait, what it is called for, and its name.
    pub fn trait_of(&self, of: SymId, env: &[Tv]) -> Option<(Trait, &'s str)> {
        let name = self.sigs.name(of);
        let i = name.rfind("::").filter(|_| !name.starts_with('<'))?;
        let (sym, Sig::Trait(sig)) = self.sigs.look(&name[..i], is_std(of))? else { return None };
        if is_std(sym) != is_std(of) { return None }
        Some((Trait { of: sym, args: env[..sig.around.gen_.types.len()].to_vec() }, &name[i + 2..]))
    }

    /// `FnOnce` with the same arguments, which says what is given.
    pub fn output_of(&self, is: &Trait) -> Trait { Trait { of: instance::calls_sym(Calls::Once), args: is.args.clone() } }
    /// The parameters, as a tuple, and the result of what can be called.
    pub fn called_as(&self, t: Tv) -> Option<(Tv, Tv)> {
        let i = self.as_struct(self.find(t))?.closure?;
        Some((self.closures[i as usize].params, self.closures[i as usize].ret))
    }
    /// `&F` is called like an `F`, if that can be shared, and `&mut F` if it can be changed. A `Box<F>` is called as an `F` is.
    pub fn called_through(&self, this: Tv, kind: Calls) -> Option<(Tv, Calls)> {
        let led = self.get(this).and_then(|d| match d.kind { Kind::Ref => Some((d.elem, Calls::Shared)), Kind::RefMut if kind > Calls::Shared => Some((d.elem, Calls::Changing)), _ => None });
        led.or_else(|| self.boxed(this).map(|to| (to, kind)))
    }
    /// Can a value of type `this` be called with the arguments in the tuple `args`?
    fn callable(&mut self, this: Tv, args: Tv, kind: Calls) -> Answer {
        let Some((params, _)) = self.called_as(this) else { return Answer::No };
        if !self.unify(params, args) { return Answer::No }
        let Some(i) = self.as_struct(this).and_then(|s| s.closure) else { return Answer::No };
        let c = &mut self.closures[i as usize];
        if let Some(has) = c.kind { return if has <= kind { Answer::Yes(Reason::Built) } else { Answer::No } }
        // What it does with its captures shows later.
        c.needed = c.needed.min(kind);
        Answer::Yes(Reason::Built)
    }

    /// What the implementations in the file say of the known traits of a declared type: the bits,
    /// and for each trait the arguments that must have it too. Gives which ones there are, and those of
    /// them for which that does not say all.
    pub fn written_traits(&mut self, sym: SymId, known: &mut u16, needs: &mut [u32; Known::NAMES.len()]) -> (u16, u16) {
        let wt = self.sigs.written_traits_of(sym, self.tests);
        if wt.custom == 0 { return (0, 0) }
        *known |= wt.custom;
        for k in 0..Known::NAMES.len() {
            if wt.custom >> k & 1 != 0 { needs[k] = wt.needs[k] }
        }
        (wt.custom, wt.special)
    }
    #[cfg(test)]
    pub(crate) fn written_traits_slow(&mut self, sym: SymId, known: &mut u16, needs: &mut [u32; Known::NAMES.len()]) -> (u16, u16) {
        let (mut custom, mut special) = (0, 0);
        for k in 0..Known::NAMES.len() {
            for i in self.sigs.impls_of(instance::known_sym(k), self.tests) {
                let Some(sig) = self.impl_sig(i) else { continue };
                let this = instance::expand_alias(self.sigs, is_std(i), &sig.around.this);
                let (name, args) = match this.as_ref() { Type::Named(n) => (n, &[][..]), Type::Of(o) => (&o.name, &o.args[..]), Type::Dyn(of) => (&of.0.name, &of.0.args[..]), _ => continue };
                // An `impl` of the library is about its own types.
                if self.sigs.look(name, is_std(i)).map(|f| f.0) != Some(sym) || sig.of.args.iter().any(|a| *a != sig.around.this && instance::expand_alias(self.sigs, is_std(i), a).as_ref() != this.as_ref()) { continue }
                let asks = |b: &crate::Bound| args.contains(&b.ty) && b.of.args.is_empty() && self.look_trait(&b.of.name, is_std(i)) == Some(instance::known_sym(k));
                let any_size = |i: usize| matches!(self.sigs.signature(sym), Some(Sig::Struct(s)) if s.generics.as_ref().is_some_and(|g| g.is_loose(i)));
                let simple = args.iter().enumerate().all(|(i, a)| matches!(a, Type::Param(p) if sig.around.gen_.is_loose(*p as usize) || !any_size(i)) && !args[..i].contains(a)) && sig.around.gen_.bounds.iter().all(asks);
                if !simple || custom >> k & 1 != 0 || !sig.around.gen_.is_quiet() || instance::is_for_some(&instance::lifetimes_named(self.sigs, is_std(i), &sig.around.this)) { special |= 1 << k }
                (*known, custom) = (*known | 1 << k, custom | 1 << k);
                needs[k] = 0;
                for (a, t) in args.iter().enumerate() {
                    let asks = |b: &crate::Bound| b.ty == *t && self.look_trait(&b.of.name, is_std(i)) == Some(instance::known_sym(k));
                    if sig.around.gen_.bounds.iter().any(asks) { needs[k] |= 1 << a }
                }
            }
        }
        (custom, special)
    }
    /// Is there an `impl` of `k` for just this type? What is not sure is not taken for granted.
    pub fn written(&self, vars: &Vars, t: Tv, k: Known) -> bool { if self.nest == 0 { self.tried.set(0) } self.has_impl(vars, instance::known_sym(k as usize), t, 0) }
    /// Is there an `unsafe impl` of `Send` or `Sync` for such a type? Then what that asks for, if it is for this one.
    pub(crate) fn marked(&self, t: Tv, need: u8) -> Option<Option<Vec<(Tv, u8)>>> {
        let of = instance::std_item(if need == SEND { "Send" } else { "Sync" })?.0;
        let mut any = false;
        for i in self.sigs.impls_for(of, self.tests, self.impl_owner(t), [self.head(t), instance::ANY_HEAD]) {
            let Some(sig) = self.impl_sig(i) else { continue };
            let this = instance::expand_alias(self.sigs, is_std(i), &sig.around.this);
            let name = match this.as_ref() { Type::Named(n) => &**n, Type::Of(o) => &*o.name, _ => continue };
            if self.sigs.look(name, is_std(i)).map(|f| f.0) != self.as_struct(t).map(|s| s.sym) { continue }
            any = true;
            let g = &sig.around.gen_;
            let mut env = vec![None; g.types.len()];
            if !self.is_like(&self.vars, this.as_ref(), t, is_std(i), &mut env) { continue }
            let mut more = vec![];
            let fits = g.bounds.iter().all(|b| {
                let (Type::Param(p), true, Some(of)) = (&b.ty, b.of.args.is_empty() && b.of.assoc.is_empty(), self.look_trait(&b.of.name, is_std(i))) else { return false };
                let Some(t) = env[*p as usize] else { return false };
                let bit = self.auto_trait(of);
                if bit != 0 { more.push((t, bit)); true } else { self.meets(&self.vars, of, t, 1) }
            });
            if fits { return Some(Some(more)) }
        }
        any.then_some(None)
    }
    fn meets(&self, vars: &Vars, of: SymId, t: Tv, depth: u32) -> bool {
        let t = vars.find(t);
        if self.givens.iter().any(|g| g.of == of && g.args.iter().all(|a| self.same(*a, t))) { return true }
        if let Some(k) = instance::known(of) && self.as_struct(t).is_none_or(|s| self.derives(s, k)) { return self.has(vars, t, k) }
        let marker = self.auto_trait(of);
        if marker != 0 { return matches!(self.auto_answer(t, marker), Answer::Yes(_)) }
        self.has_impl(vars, of, t, depth)
    }
    fn has_impl(&self, vars: &Vars, of: SymId, t: Tv, depth: u32) -> bool {
        let t = vars.find(t);
        self.tried.set(self.tried.get() + 1);
        if depth > MAX_DEPTH || self.tried.get() > MAX_TRIED { self.goes_on(Over::Trait) }
        // An `impl` whose bounds are not that simple may have been looked for before.
        if self.found.iter().chain(&vars.1).any(|(f, _)| f.of == of && f.args.iter().all(|a| self.same(*a, t))) { return true }
        !self.is_over() && self.sigs.impls_for(of, self.tests, self.impl_owner(t), [self.head(t), instance::ANY_HEAD]).find(|&i| {
            let Some(sig) = self.impl_sig(i) else { return false };
            let g = &sig.around.gen_;
            let mut env = vec![None; g.types.len()];
            let this = instance::expand_alias(self.sigs, is_std(i), &sig.around.this);
            self.is_like(vars, this.as_ref(), t, is_std(i), &mut env) && sig.of.args.iter().all(|a| *a == sig.around.this || instance::expand_alias(self.sigs, is_std(i), a).as_ref() == this.as_ref()) && env.iter().enumerate().all(|(i, t)| g.is_loose(i) || t.is_none_or(|t| !self.is_unsized(vars.settle(t)))) && g.bounds.iter().all(|b| {
                // What comes out of an iterator of the library is in one of its fields if it matters, as in `Peekable`.
                if is_std(i) && matches!(b.ty, Type::Assoc(_)) && let (Some(k), Some(s)) = (instance::known(of), self.as_struct(t)) { return self.fields_of(s).iter().all(|f| self.has(vars, f.ty, k)) }
                let (Type::Param(p), Some(of)) = (&b.ty, self.look_trait(&b.of.name, is_std(i))) else { return false };
                let Some(t) = env[*p as usize] else { return false };
                // Whoever makes a type of the library had to show what is called, and what comes out of an iterator.
                if is_std(i) && instance::calls(of).is_some() { return self.called_as(t).is_some() || self.givens.iter().any(|g| instance::calls(g.of).is_some() && self.same(g.args[0], t)) }
                if !b.of.args.is_empty() || !b.of.assoc.is_empty() && !is_std(i) { return self.bound_holds(vars, i, &env, b) }
                self.meets(vars, of, t, depth + 1)
            })
        }).is_some_and(|i| { self.used_indirectly(i); true })
    }
    /// Does this bound of an `impl` hold if its parameters stand for those in `env`, as in `T: Into<char>`? That is
    /// asked in a context of its own, which only knows whole types.
    fn bound_holds(&self, vars: &Vars, sym: SymId, env: &[Option<Tv>], b: &crate::Bound) -> bool {
        let whole = |t: &Tv| !self.any(vars, *t, &|v| is_var(v) && !(self.last && vars.state(v) > ANY) || is_param(v) || v == ERR) && !self.has_new_closure(*t);
        if self.asked > 8 || !env.iter().all(|t| t.as_ref().is_some_and(whole)) { return false }
        let args: Vec<Type> = env.iter().flatten().map(|t| self.write(vars.settle(*t))).collect();
        let mut inner = Types::new(self.sigs);
        (inner.asked, inner.tests) = (self.asked + 1, self.tests);
        let env = args.iter().map(|t| inner.known(t)).collect();
        let yes = inner.inside(sym, env, |tt| {
            let Ok(this) = tt.resolve_unsized(&b.ty) else { return false };
            let Ok((is, assoc)) = tt.trait_ref(this, &b.of) else { return false };
            matches!(tt.satisfy(&Want { is, assoc, at: (0, 0), by: None, open: None }, 0), Answer::Yes(_))
        });
        for of in inner.all_uses() { self.used_indirectly(of) }
        yes && !inner.blocked && inner.wants.is_empty() && !inner.is_over()
    }
    /// Is it the type that is written, if its parameters stand for those in `env`?
    fn is_like(&self, vars: &Vars, w: &Type, t: Tv, std: bool, env: &mut [Option<Tv>]) -> bool {
        let w = if matches!(w, Type::Named(_) | Type::Of(_)) { instance::expand_alias(self.sigs, std, w) } else { std::borrow::Cow::Borrowed(w) };
        let w = w.as_ref();
        let t = vars.find(t);
        let parts: Vec<Tv> = match (self.as_struct(t), self.get(t)) {
            (Some(s), _) => s.args.clone(),
            (_, Some(d)) if d.kind.is_compound() => self.parts_of(d).to_vec(),
            (_, Some(d)) => vec![d.elem],
            _ => vec![],
        };
        let kind = self.kind(t);
        let (kind_is, of): (bool, Vec<&Type>) = match w {
            Type::Param(i) => return match env[*i as usize] { Some(old) => self.same(old, t), None => { env[*i as usize] = Some(t); true } },
            Type::Number(n) => return match **n {
                Len::Param(i) => env[i as usize].replace(t).is_none_or(|old| old == t),
                Len::Value(value) => self.number_of(t) == Some(value),
                _ => false,
            },
            Type::Prim(p) => return *p as Tv == t,
            Type::String => return t == STRING,
            Type::Str => return t == STR,
            Type::Ref(_, t2) if **t2 == Type::Str => return t == REF_STR,
            Type::Named(n) => return self.as_struct(t).is_some_and(|s| self.sigs.look(n, std).map(|f| f.0) == Some(s.sym)),
            Type::Of(o) => (self.as_struct(t).is_some_and(|s| self.sigs.look(&o.name, std).map(|f| f.0) == Some(s.sym)), o.args.iter().collect()),
            Type::Dyn(of) => (self.as_struct(t).is_some_and(|s| s.object && Some(s.markers) == self.marker_bits(&of.2, std) && s.closure.is_none() && self.look_trait(&of.0.name, std) == Some(s.sym)), self.object_parts(&of.0)),
            Type::Pointer(of) => {
                let [params, ret, binds] = parts[..] else { return false };
                // What stands for a parameter is not known to `new_lives`, so such a one may have no references.
                let (mut open, mut lives) = (false, false);
                for p in of.parts() { p.walk(&mut |t| { open |= matches!(t, Type::Param(_)); lives |= matches!(t, Type::Ref(..) | Type::RefMut(..)) }) }
                let new = if open && !self.in_copy { (!lives).then_some(0) } else { self.new_lives(of).ok() };
                return self.is_pointer(t) && new.is_some() && new == self.number_of(vars.find(binds)) && of.parts().zip([params, ret]).all(|(w, t)| self.is_like(vars, w, t, std, env));
            }
            Type::Vec(t) => (kind == Some(Kind::Vec), vec![t]),
            Type::Slice(t) => (kind == Some(Kind::Slice), vec![t]),
            Type::Option(t) => (kind == Some(Kind::Option), vec![t]),
            Type::Ref(_, t) => (kind == Some(Kind::Ref), vec![t]),
            Type::RefMut(_, t) => (kind == Some(Kind::RefMut), vec![t]),
            Type::Result(b) => (kind == Some(Kind::Result), vec![&b.0, &b.1]),
            Type::Tuple(all) => (kind == Some(Kind::Tuple), all.iter().collect()),
            Type::Array(a) => match (&a.1, self.get(t)) {
                (Len::Param(i), Some(d)) if d.kind == Kind::Array => {
                    let n = self.len_type(d.len);
                    if let Some(old) = env[*i as usize].replace(n) && old != n { return false }
                    (true, vec![&a.0])
                }
                _ => return false,
            },
            _ => return false,
        };
        kind_is && of.len() == parts.len() && of.into_iter().zip(parts).all(|(w, t)| self.is_like(vars, w, t, std, env))
    }
    pub fn look_trait(&self, name: &str, std: bool) -> Option<SymId> { self.sigs.look(name, std).filter(|f| matches!(f.1, Sig::Trait(_))).map(|f| f.0) }
}

/// How many of the arguments of a `dyn` are associated types.
fn names_len(s: &Struct, tt: &Types) -> usize { if s.closure.is_some() { 1 } else { tt.trait_sig(s.sym).map_or(0, |t| t.assoc.len()) } }
#[cold]
pub fn unwritten(of: &TraitRef, n: usize) -> Trouble {
    Trouble::Report("missing-lifetime", format!("`{}` has {n} lifetime parameter{}, which must be given here", of.name, if n == 1 { "" } else { "s" }), None)
}
fn no_assoc(tt: &Types, of: SymId, name: &str) -> Trouble {
    Trouble::Report("unknown-type", format!("the trait `{}` has no associated type `{name}`", tt.sigs.name(of)), None)
}
