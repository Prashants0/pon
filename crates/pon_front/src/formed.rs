//! Types that are written or made must keep the bounds of their own declarations: with
//! `struct A<T: Copy>`, nobody may say `A<String>`, not even where no value of it is made.
use crate::traits::{Answer, Trait, Want};
use crate::types::*;
use crate::written::{ANON, Around, BOUND, Bound, FIRST, Generics, STATIC, TraitRef};
use crate::instance::is_std;
use crate::{AliasSig, FnSig, Sig, StructSig, TraitSig, Type};
use pon_ir::SymId;

impl Types<'_> {
    /// May this type demand something of the lifetimes and type parameters in it, as `&'a T` does? Most do not, and need no
    /// closer look. `std`: names are those of the library.
    pub fn demands(&self, t: &Type, std: bool) -> bool {
        let mut any = false;
        t.walk_if(&mut |t| {
            if any { return false }
            any = match t {
                Type::Ref(l, t) | Type::RefMut(l, t) => *l < BOUND && { let mut open = false; t.walk(&mut |t| open |= matches!(t, Type::Param(_) | Type::Assoc(_))); open || t.lifetimes().iter().any(|l| *l != STATIC) },
                Type::Of(of) => match self.sigs.look(&of.name, std) {
                    Some((_, Sig::Struct(StructSig { generics: Some(g), .. }))) => !g.bounds.is_empty() || !g.outlives.is_empty() || !g.lasting.is_empty() || of.lives.iter().filter(|l| **l < BOUND).count() + of.args.len() > 1,
                    Some((_, Sig::Alias(AliasSig { generics: Some(_), .. }))) => true,
                    _ => false,
                },
                Type::Dyn(of) => self.demands_itself(&of.0, std),
                Type::Assoc(a) => a.1.as_ref().is_some_and(|of| self.demands_itself(of, std)),
                _ => false,
            };
            !any
        });
        any
    }
    /// The same for one in a body that names no lifetime.
    pub fn demands_ever(&self, t: &Type) -> bool {
        let (mut open, mut any) = (false, false);
        t.walk(&mut |t| match t {
            Type::Param(_) | Type::Assoc(_) => open = true,
            Type::Of(_) | Type::Dyn(_) => any = true,
            _ => {}
        });
        open && any && self.demands(t, self.frame.std)
    }
    /// The same for the types that a trait is given, and the trait.
    pub fn demands_by(&self, of: &TraitRef, std: bool) -> bool { self.demands_itself(of, std) || of.parts().any(|t| self.demands(t, std)) }
    fn demands_itself(&self, of: &TraitRef, std: bool) -> bool {
        matches!(self.sigs.look(&of.name, std), Some((s, Sig::Trait(t))) if !is_std(s) && (t.around.gen_.bounds.len() > 1 || !t.around.gen_.outlives.is_empty() || !t.around.gen_.lasting.is_empty()))
    }
    pub fn demanded(&self, bounds: &[Bound]) -> bool { bounds.iter().any(|b| self.demands_by(&b.of, self.frame.std) || self.demands(&b.ty, self.frame.std)) }
    /// Must `flow::formed` look at what these declarations say?
    pub fn block_demands(&self, a: &Around) -> bool { self.demanded(&a.gen_.bounds) || self.is_bounded(&a.this) }
    /// Does it name a type or trait whose declaration asks for traits? Nobody who has such a value has seen to that.
    pub fn is_bounded(&self, t: &Type) -> bool { !matches!(t, Type::Prim(_)) && self.is_strict() && self.bounded(t, self.frame.std, 8) }
    fn bounded(&self, t: &Type, std: bool, depth: u32) -> bool {
        let mut any = false;
        t.walk(&mut |t| any = any || match t {
            Type::Of(_) | Type::Named(_) => match self.sigs.look(match t { Type::Of(of) => &of.name, Type::Named(n) => n, _ => "" }, std) {
                Some((_, Sig::Struct(StructSig { generics: Some(g), .. }))) => !g.bounds.is_empty(),
                Some((s, Sig::Alias(a))) => depth == 0 || self.bounded(&a.ty, is_std(s), depth - 1),
                _ => false,
            },
            _ => false,
        });
        any
    }
    pub fn trait_demands(&self, t: &TraitSig) -> bool {
        self.demanded(&t.around.gen_.bounds[1..]) || t.supers.iter().chain(t.assoc.iter().flat_map(|a| &a.bounds)).any(|b| self.demands_by(b, self.frame.std))
    }
    pub fn function_demands(&self, f: &FnSig, constant: bool) -> bool {
        !f.is_plain() && (constant && self.demands(&f.ret, self.frame.std) || f.params.iter().chain([&f.ret]).any(|t| self.is_bounded(t)) || f.generics.as_ref().is_some_and(|g| {
            self.demanded(&g.bounds[g.around.as_ref().map_or(0, |a| a.gen_.bounds.len())..])
        }))
    }
    /// Has any type seen so far a declaration with bounds? Most programs have none, and need no look at all.
    pub fn is_strict(&self) -> bool {
        // Those before `plain` have none.
        let n = self.structs[self.plain.get()..].iter().take_while(|s| s.args.is_empty() || self.bounds_of(s.sym).is_empty()).count();
        self.plain.set(self.plain.get() + n);
        self.plain.get() < self.structs.len()
    }

    /// What is wrong with the arguments of the declared types in `t`, if anything.
    pub fn ill_formed(&mut self, t: Tv) -> Option<String> {
        let t = self.find(t);
        if let Some(s) = self.as_struct(t) {
            if let Some(i) = s.closure {
                let l = &self.closures[i as usize];
                let (params, ret) = (l.params, l.ret);
                return self.ill_formed(params).or_else(|| self.ill_formed(ret));
            }
            if s.object {
                let args = s.args.clone();
                let is = self.object_traits(t).into_iter().next()?;
                let own = self.trait_sig(is.of).map_or(&[][..], |s| &s.assoc);
                return args.iter().find_map(|a| self.ill_formed(*a)).or_else(|| self.unmet(is.of, self.bounds_of(is.of).get(1..).unwrap_or(&[]), &is.args)).or_else(|| own.iter().find_map(|a| {
                    let this = self.object_assoc(&is, &a.name)?;
                    a.bounds.iter().find_map(|b| {
                        let (b, assoc) = self.inside(is.of, is.args.clone(), |tt| tt.trait_ref(this, b)).ok()?;
                        let count = self.wants.len();
                        let answer = self.satisfy(&Want { is: b.clone(), assoc, at: self.at, by: None }, 0);
                        self.wants.truncate(count);
                        matches!(answer, Answer::No).then(|| self.lacks(&b))
                    })
                }));
            }
            if s.args.is_empty() { return None }
            let (sym, args) = (s.sym, s.args.clone());
            return args.iter().find_map(|a| self.ill_formed(*a)).or_else(|| self.unmet(sym, self.bounds_of(sym), &args));
        }
        let d = self.get(t)?;
        if d.kind.is_compound() { self.parts_of(d).to_vec().into_iter().find_map(|p| self.ill_formed(p)) } else if self.find(d.elem) < STRUCT { None } else { self.ill_formed(d.elem) }
    }
    /// The first of these bounds of `sym` that does not hold for the arguments `env`.
    pub(crate) fn unmet(&mut self, sym: SymId, bounds: &[Bound], env: &[Tv]) -> Option<String> {
        if bounds.is_empty() { return None }
        let count = self.wants.len();
        let wrong = self.inside(sym, env.to_vec(), |tt| bounds.iter().find_map(|b| {
            let this = tt.resolve_unsized(&b.ty).ok()?;
            let (is, assoc) = tt.trait_ref(this, &b.of).ok()?;
            let want = Want { is, assoc, at: tt.at, by: None };
            if let Answer::No = tt.satisfy(&want, 0) { Some(want) } else { None }
        }));
        self.wants.truncate(count);
        let w = wrong?;
        let mut m = self.lacks(&w.is);
        if let Answer::Yes(_) = self.ask(&w.is, 0) {
            m = format!("`{}` implements `{}`", self.show(&self.vars, w.is.args[0]), self.show_trait(&w.is));
            for (name, t) in &w.assoc { m += &format!(", but its `{name}` is not `{}`", self.show(&self.vars, *t)) }
            self.wants.truncate(count);
        }
        Some(format!("{m}, which `{}` asks for where it is declared", crate::names::shown(self.sigs.name(sym))))
    }
    /// The same for a trait with arguments: `is.args[0]` is what has it.
    pub fn ill_formed_trait(&mut self, is: &Trait, assoc: &[(Box<str>, Tv)]) -> Option<String> {
        let wrong = is.args.iter().chain(assoc.iter().map(|a| &a.1)).copied().collect::<Vec<_>>().into_iter().find_map(|t| self.ill_formed(t));
        // The first bound of a trait only says that it is the trait.
        wrong.or_else(|| self.unmet(is.of, self.bounds_of(is.of).get(1..).unwrap_or(&[]), &is.args))
    }
    /// The same for bounds as they are written in the declaration that is checked.
    pub fn ill_formed_bounds(&mut self, bounds: &[Bound]) -> Option<String> { bounds.iter().find_map(|b| self.ill_formed_bound(&b.ty, &b.of)) }
    pub fn ill_formed_bound(&mut self, ty: &Type, of: &TraitRef) -> Option<String> {
        if let Err(Trouble::Report(_, m, _)) = self.trait_named(&of.name) { return Some(m) }
        // Rust would then use nothing but this one, even where another lifetime is needed.
        let one = |t: &Type| t.lifetimes().iter().any(|l| (FIRST..BOUND).contains(l));
        if one(ty) { let mut any = false; for t in of.parts().chain([ty]) { t.walk(&mut |t| any |= matches!(t, Type::Param(_))) } if !any { return Some("a bound for a type with one certain lifetime is not supported; leave it out, as it needs no bound".into()) } }
        // One that says nothing of the parameters must hold, as nobody could make it so.
        let (mut open, mut all) = (false, vec![]);
        let calls = self.look(&of.name).is_some_and(|t| crate::instance::calls(t.0).is_some());
        for t in of.args.iter().chain(of.assoc.iter().map(|a| &a.1)).filter(|_| !calls).chain([ty]) { self.lifetimes(t, &mut all) }
        if all.contains(&ANON) { return Some("a type here has a lifetime, which must be declared, as in `Name<'a>`".into()) }
        let is_open = |t: &Type| { let mut open = t.lifetimes().iter().any(|l| *l != STATIC); t.walk(&mut |t| open |= matches!(t, Type::Param(_) | Type::Opaque(_) | Type::Hidden(_))); open };
        for t in of.args.iter().chain([ty]) { open |= is_open(t) }
        // Here it is not given.
        let (given, equal) = (std::mem::take(&mut self.givens), std::mem::take(&mut self.equal));
        let means = if open { None } else { self.resolve_unsized(ty).ok().and_then(|this| Some((this, self.trait_ref(this, of).ok()?))) };
        (self.givens, self.equal) = (given, equal);
        if let Some((this, (is, mut assoc))) = means {
            let count = self.wants.len();
            let (given, equal) = (std::mem::take(&mut self.givens), std::mem::take(&mut self.equal));
            let mut answer = self.ask(&is, 0);
            let mut wrong = None;
            if of.assoc.iter().any(|a| is_open(&a.1)) { assoc.clear() }
            if let Answer::Yes(_) = answer && !assoc.is_empty() {
                wrong = Some(format!("the associated types of `{}` for `{}` are not these", self.show_trait(&is), self.show(&self.vars, this)));
                answer = self.satisfy(&Want { is: is.clone(), assoc, at: self.at, by: None }, 0);
            }
            (self.givens, self.equal, _) = (given, equal, self.wants.truncate(count));
            if let Answer::No = answer { return Some(wrong.unwrap_or_else(|| self.lacks(&is))) }
        }
        if of.args.is_empty() && of.assoc.is_empty() && !matches!(ty, Type::Of(_)) && self.look(&of.name).is_none_or(|t| !matches!(t.1, Sig::Trait(t) if t.around.gen_.bounds.len() > 1)) { return None }
        let this = self.resolve_unsized(ty).ok()?;
        let (is, assoc) = self.trait_ref(this, of).ok()?;
        self.ill_formed_trait(&is, &assoc)
    }
    /// The bounds that a function itself has, without those of the block around it, and what is said of the types that it hides.
    pub fn ill_formed_header(&mut self, g: &Generics) -> Option<String> {
        let around = g.around.as_ref().map_or(0, |a| a.gen_.bounds.len());
        // Where a trait stands in the header, the block itself says what is wrong there.
        if let Some(a) = g.around.as_ref().filter(|a| a.of.is_none() && a.this != Type::Param(0)) {
            let wrong = self.resolve(&a.this, "", At::Fn).ok().and_then(|t| self.ill_formed(t)).or_else(|| self.ill_formed_bounds(&a.gen_.bounds));
            if wrong.is_some() { return wrong }
        }
        self.ill_formed_bounds(g.bounds.get(around..).unwrap_or(&[])).or_else(|| g.opaque.iter().enumerate().find_map(|(i, list)| list.iter().find_map(|b| {
            let this = self.hiding.get(i).copied().unwrap_or(UNIT);
            let (is, assoc) = self.trait_ref(this, b).ok()?;
            is.args[1..].iter().chain(assoc.iter().map(|a| &a.1)).copied().collect::<Vec<_>>().into_iter().find_map(|t| self.ill_formed(t))
        })))
    }
}
