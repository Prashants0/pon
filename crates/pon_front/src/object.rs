//! `dyn Trait`: something of which only a trait is known.
//!
//! Its type is a `Struct` with the number of the trait. The arguments are those of the trait and then
//! its associated types; `dyn Fn(A) -> B` has those of `fn(A) -> B`. Its lifetimes are that of `dyn Trait + 'a` and then those
//! that the trait is given.
//! It has no size, so a reference to it consists of an address and that of a table. In this come first
//! the function that drops the value, or 0, and then those of the trait and of the ones that it asks for. Behind that
//! stand the same for each of the latter alone.
use crate::instance::{self, Calls, is_std};
use crate::traits::Trait;
use crate::types::*;
use crate::written::{Bound, TraitRef, last};
use crate::{FnSig, Known, MethodSig, TraitSig, Type};
use pon_ir::SymId;

/// Traits of the library that work as `dyn`.
const FROM_LIBRARY: [&str; 14] = ["Any", "ErrorKey", "Send", "Sync", "Read", "IoWrite", "BufRead", "Seek", "Debug", "Display", "Error", "ToString", "FmtWrite", "Iterator"];

impl<'s> Types<'s> {
    pub fn is_object(&self, t: Tv) -> bool { self.as_struct(t).is_some_and(|s| s.object) }
    /// The type `dyn of`.
    pub fn object(&mut self, of: &TraitRef, owner: &str, at: At, markers: u8) -> Result<Tv, Trouble> {
        let (sym, sig) = self.trait_named(&of.name)?;
        if instance::calls(sym).is_some() {
            self.used(sym);
            let args = self.signature_args(of, owner, at)?;
            // The data and function pointers take two argument registers.
            let mut params = vec![UNIT];
            params.extend(self.parts(args[0], Kind::Tuple));
            if crate::lower::fits_in(self, &self.vars, &params, args[1], crate::lower::ROOM - 2).is_none() {
                return Err(Trouble::Report("unsupported", "these parameters and result need too many registers for a `dyn Fn` call; group some parameters in a struct".into(), None));
            }
            return Ok(self.object_of(sym, args, markers));
        }
        if !self.in_copy && let Some(m) = self.not_an_object(sym) {
            return Err(Trouble::Report("unsupported", format!("`dyn {}` is not possible, because {m}", last(&of.name)), None));
        }
        let wants = sig.around.gen_.types.len() - 1;
        if of.args.len() != wants { return Err(Trouble::Report(if of.args.len() < wants { "missing-type" } else { "wrong-count" }, format!("`{}` has {wants} type parameter{}, but this gives {}", of.name, if wants == 1 { "" } else { "s" }, of.args.len()), None)) }
        let (is, assoc) = self.trait_ref(ERR, of)?;
        let mut args = is.args[1..].to_vec();
        for a in &sig.assoc {
            let Some((_, t)) = assoc.iter().find(|b| b.0 == a.name) else {
                return Err(Trouble::Report("missing-type", format!("`dyn {0}` must say what `{1}` is, as in `dyn {0}<{1} = i32>`", last(&of.name), a.name), None));
            };
            args.push(*t);
        }
        if let Some((name, _)) = assoc.iter().find(|a| !sig.assoc.iter().any(|b| a.0 == b.name)) {
            return Err(Trouble::Report("unknown-type", format!("the trait `{}` has no associated type `{name}`", last(&of.name)), None));
        }
        Ok(self.object_of(sym, args, markers))
    }
    /// The same with these arguments.
    pub fn object_of(&mut self, sym: SymId, args: Vec<Tv>, markers: u8) -> Tv {
        // A set of auto traits without a principal trait still needs a
        // stable table identity. Use the lowest bit as its representative.
        let bit = self.auto_trait(sym);
        let (sym, markers) = if bit == 0 { (sym, markers) } else {
            let all = bit | markers;
            let first = all & all.wrapping_neg();
            let name = if first == SEND { "Send" } else { "Sync" };
            (instance::std_item(name).unwrap().0, all ^ first)
        };
        if let Some(i) = self.declared_as(sym, &args, Some(markers)) { return STRUCT + i as u32 }
        self.used(sym);
        let mut known = 0;
        for s in self.asked_for(sym) { if let Some(k) = instance::known(s) { known |= k.bit() } }
        // What `impl .. for dyn Trait` adds.
        let (mut special, by_trait) = (0, known);
        if self.sigs.has_impls() && !is_std(sym) { special = self.written_traits(sym, &mut known, &mut [0; Known::NAMES.len()]).1 & !by_trait }
        // The library says itself how it writes `dyn Any`.
        if is_std(sym) && self.sigs.name(sym) == "Any" { (known, special) = (known | Known::Debug.bit(), special | Known::Debug.bit()) }
        self.new_object(sym, args, instance::calls(sym), known, special, markers)
    }
    /// The trait itself and all that it asks for, each once.
    pub(crate) fn asked_for(&self, sym: SymId) -> Vec<SymId> {
        let (mut all, mut i) = (vec![sym], 0);
        while i < all.len() {
            self.used_indirectly(all[i]);
            for s in self.trait_sig(all[i]).iter().flat_map(|s| &s.supers) {
                if let Some(s) = self.look_trait(&s.name, is_std(all[i])) && !all.contains(&s) { all.push(s) }
            }
            i += 1;
        }
        all
    }

    /// The types that are written in `dyn of`, in the order of its arguments.
    pub fn object_parts<'t>(&self, of: &'t TraitRef) -> Vec<&'t Type> {
        let Some((_, sig)) = self.look_trait(&of.name, false).and_then(|s| Some((s, self.trait_sig(s)?))).filter(|_| of.assoc.len() > 1) else { return of.parts().collect() };
        of.args.iter().chain(sig.assoc.iter().filter_map(|a| of.assoc.iter().find(|b| b.0 == a.name).map(|b| &b.1))).collect()
    }

    /// Why nothing can be a `dyn` of this trait, if so.
    fn not_an_object(&self, sym: SymId) -> Option<String> {
        for (i, of) in self.asked_for(sym).into_iter().enumerate() {
            let (name, sig) = (last(self.sigs.name(of)), self.trait_sig(of)?);
            let what = || if i == 0 { "it".to_string() } else { format!("it asks for `{}`, which", crate::names::shown(name)) };
            if is_std(of) && !FROM_LIBRARY.contains(&name) || i > 0 && !sig.assoc.is_empty() {
                return Some(match i { 0 => "that trait of the library is not supported here".into(), _ if instance::is_sized(of) => "it is only for types with a fixed size".into(), _ => format!("{} is not supported in one", what()) });
            }
            if is_std(of) { continue }
            let g = &sig.around.gen_;
            if g.bounds.iter().skip(1).any(|b| matches!(b.ty, Type::Param(0)) && !sig.supers.contains(&b.of)) {
                return Some(format!("{} has a `where` bound on `Self`, which is not supported in one", what()));
            }
            // As in rustc: nobody could say which types these are.
            if !sig.families.is_empty() { return Some(format!("{} has a type with lifetimes of its own", what())) }
            if !g.lasting.is_empty() || !g.outlives.is_empty() { return Some(format!("{} says how long something lasts, which is not supported in one", what())) }
            // One that is not written is `Self`.
            let own = |s: &TraitRef| s.parts().any(names_self) || self.look(&s.name).is_some_and(|f| if let crate::Sig::Trait(t) = f.1 { is_std(f.0) && t.around.gen_.types.len() > 1 + s.args.len() } else { false });
            if sig.supers.iter().any(own) { return Some(format!("{} asks for a trait that is about `Self`", what())) }
            for m in &sig.methods { if let Some(why) = refused(sig, m) { return Some(format!("{} {why}", if i == 0 { format!("its function `{}`", m.name) } else { format!("it asks for `{name}`, whose function `{}`", m.name) })) } }
        }
        None
    }

    /// The traits that an object has: the one that it is named after, and those that this asks for.
    pub fn object_traits(&mut self, t: Tv) -> Vec<Trait> {
        let t = self.find(t);
        let Some(s) = self.as_struct(t).filter(|s| s.object) else { return vec![] };
        let (of, mut args) = (s.sym, vec![t]);
        let count = self.trait_sig(of).map_or(1, |s| s.around.gen_.types.len());
        args.extend(&s.args[..count - 1]);
        self.with_supers(Trait { of, args })
    }
    /// A trait and those that it asks for.
    fn with_supers(&mut self, is: Trait) -> Vec<Trait> {
        let (mut all, mut i) = (vec![is], 0);
        while i < all.len() {
            for s in self.supers(&all[i].clone()) { if !all.iter().any(|a: &Trait| a.of == s.of && a.args.iter().zip(&s.args).all(|(x, y)| self.same(*x, *y))) { all.push(s) } }
            i += 1;
        }
        all
    }
    /// The names of the associated types that it says, which `dyn Fn(..)` calls as `FnOnce` does.
    pub fn object_names(&self, is: &Trait) -> Vec<Box<str>> {
        if instance::calls(is.of).is_some() { return vec!["Output".into()] }
        self.trait_sig(is.of).map_or(vec![], |s| s.assoc.iter().map(|a| a.name.clone()).collect())
    }
    /// What an object says that the associated type `name` of its trait is.
    pub fn object_assoc(&self, is: &Trait, name: &str) -> Option<Tv> {
        let s = self.as_struct(self.find(is.args[0])).filter(|s| s.object && s.sym == is.of)?;
        if s.closure.is_some() { return Some(s.args[1]) }
        let i = self.trait_sig(is.of)?.assoc.iter().position(|a| *a.name == *name)?;
        s.args.get(is.args.len() - 1 + i).copied()
    }
    /// The functions in the table of an object, in their order: the trait, and the function in that.
    pub fn in_table(&mut self, t: Tv) -> Vec<(Trait, SymId)> { let all = self.object_traits(t); self.functions_of(all) }
    /// After them comes a whole table for each trait that the one of an object asks for, so that a reference to it can turn
    /// into one to the `dyn` of that: which they are, and what is in them.
    pub fn tables_within(&mut self, t: Tv) -> Vec<(Trait, Vec<(Trait, SymId)>)> {
        let all: Vec<Trait> = self.object_traits(t).into_iter().skip(1).filter(|is| self.auto_trait(is.of) == 0 && instance::calls(is.of).is_none()).collect();
        all.into_iter().map(|is| { let own = self.with_supers(is.clone()); (is, self.functions_of(own)) }).collect()
    }
    /// Where in the table of the object `t` the one for the object `to` begins, in words, if `t` has its trait.
    pub fn table_within(&mut self, t: Tv, to: Tv) -> Option<u32> {
        let (of, args) = { let s = self.as_struct(self.find(to)).filter(|s| s.object)?; (s.sym, s.args.clone()) };
        let mut at = 1 + self.in_table(t).len();
        for (is, own) in self.tables_within(t) {
            if is.of == of && is.args.len() == 1 + args.len() && is.args[1..].iter().zip(&args).all(|(a, b)| self.same(*a, *b)) { return Some(at as u32) }
            at += 1 + own.len();
        }
        None
    }
    fn functions_of(&mut self, traits: Vec<Trait>) -> Vec<(Trait, SymId)> {
        let mut all = vec![];
        for is in traits {
            let Some(sig) = self.trait_sig(is.of) else { continue };
            for m in sig.methods.iter().filter(|m| in_table(sig, m)) {
                if let Some(f) = self.function_of(is.of, &m.name) { all.push((is.clone(), f)) }
            }
        }
        all
    }
    fn function_of(&self, of: SymId, name: &str) -> Option<SymId> {
        self.sigs.look(&format!("{}{}::{name}", if is_std(of) { "::" } else { "" }, self.sigs.name(of)), false).map(|f| f.0)
    }
    /// If a function of a trait is called for an object: which one in its table.
    pub fn place_in_table(&mut self, of: SymId, env: &[Tv]) -> Option<u32> {
        let (is, _) = self.trait_of(of, env)?;
        if !self.is_object(self.find(is.args[0])) { return None }
        self.in_table(is.args[0]).iter().position(|(i, f)| *f == of && i.args.iter().zip(&is.args).all(|(a, b)| self.same(*a, *b))).map(|i| i as u32)
    }
    /// How `dyn Fn(A) -> B` is called.
    pub fn object_calls(&self, t: Tv) -> Option<Calls> { self.as_struct(t).filter(|s| s.object).and_then(|s| instance::calls(s.sym)) }
}

fn names_self(t: &Type) -> bool {
    let mut any = false;
    t.walk_if(&mut |t| { any |= *t == Type::Param(0); !matches!(t, Type::Assoc(a) if a.0 == Type::Param(0) && a.1.as_ref().is_none_or(|of| !of.args.iter().any(names_self))) });
    any
}
/// Its own bounds, without those of the trait.
fn own_bounds<'t>(sig: &TraitSig, f: &'t FnSig) -> &'t [Bound] { f.generics.as_ref().map_or(&[], |g| g.bounds.get(sig.around.gen_.bounds.len()..).unwrap_or(&[])) }
fn own_types(sig: &TraitSig, f: &FnSig) -> usize { f.generics.as_ref().map_or(0, |g| g.types.len().saturating_sub(sig.around.gen_.types.len())) }
/// With `where Self: Sized`, an object does without it.
fn is_for_sized(sig: &TraitSig, m: &MethodSig) -> bool { own_bounds(sig, &m.sig).iter().any(|b| b.ty == Type::Param(0) && last(&b.of.name) == "Sized") }
fn is_by_reference(f: &FnSig) -> bool { f.has_self && matches!(&f.params[0], Type::Ref(_, t) | Type::RefMut(_, t) if **t == Type::Param(0)) }
/// Has it a `self: Box<Self>` or `self: Rc<Self>`? Of these the table is a part, as of a reference.
fn is_by_owner(f: &FnSig) -> bool { f.typed && matches!(&f.params[0], Type::Of(o) if o.args == [Type::Param(0)]) }
fn in_table(sig: &TraitSig, m: &MethodSig) -> bool {
    !is_for_sized(sig, m) && (is_by_reference(&m.sig) || is_by_owner(&m.sig)) && own_types(sig, &m.sig) == 0 && !m.sig.params[1..].iter().chain([&m.sig.ret]).any(names_self)
}
/// At least as many registers as its parameters need, of those that are not for F64: see `lower::by_address`.
fn needs(f: &FnSig) -> usize {
    let one = |t: &Type| match t {
        Type::Prim(p) => match *p as Tv { UNIT | F64 | F32 => 0, I128 | U128 => 2, _ => 1 },
        Type::Ref(_, t) | Type::RefMut(_, t) => 1 + matches!(**t, Type::Str | Type::Slice(_) | Type::Dyn(_) | Type::Param(_) | Type::Assoc(_)) as usize,
        _ => 1,
    };
    let hidden = !matches!(f.ret, Type::Prim(_)) as usize;
    1 + hidden + f.params[1..].iter().map(one).sum::<usize>()
}
/// What keeps this function of a trait of the program from being called for a `dyn`.
fn refused(sig: &TraitSig, m: &MethodSig) -> Option<&'static str> {
    if is_for_sized(sig, m) { return None }
    let f = &m.sig;
    Some(if !f.has_self { "has no `self`; write `where Self: Sized` after it if a `dyn` can do without" }
    else if own_types(sig, f) > 0 { "has type parameters; write `where Self: Sized` after it if a `dyn` can do without, or take a `&dyn Trait` there" }
    else if f.params[1..].iter().chain([&f.ret]).any(names_self) { "takes or gives a `Self`; write `where Self: Sized` after it if a `dyn` can do without" }
    else if f.generics.as_ref().is_some_and(|g| !g.opaque.is_empty()) { "gives an `impl Trait`; write `where Self: Sized` after it if a `dyn` can do without, or give a `Box<dyn Trait>`" }
    else if needs(f) > 7 { "has too many parameters for one; put some of them together in a struct" }
    else if !own_bounds(sig, f).is_empty() { "has bounds, which are not supported in one" }
    else if f.params[0] != Type::Param(0) && !is_by_reference(f) && !is_by_owner(f) { "has a `self` of a type that is not supported" }
    else { return None })
}
