//! What the types in the header of a declaration demand of its lifetimes and type parameters, as `&'a T` needs `T: 'a`.
//! Some of that is known because whoever uses the declaration must see to it, and the rest it must say itself.
use super::loans::MAX_LIVES;
use super::*;
use crate::instance::is_std;
use crate::traits::Trait;
use crate::written::{Bound, FIRST, TraitRef};

impl<'s> Flow<'_, '_, 's> {
    /// See `formed`.
    pub(super) fn header_formed(&mut self, of: &Header, at: (u32, u32)) -> bool {
        if let Header::Function(sig) = of {
            let Some(n) = self.enter_function(sig) else { return false };
            self.agree_early(at);
            let n = Names { sound: true, own: true, ..n.names(at) };
            self.strict = true;
            if is_constant(self.tt, self.sym) { self.annotate(&sig.ret, ERR, n, &mut vec![]) }
            else { for t in sig.params.iter().chain([&sig.ret]).filter(|t| self.tt.is_bounded(t)).collect::<Vec<_>>() { self.annotate(t, ERR, Names { anon: if std::ptr::eq(t, &sig.ret) { n.anon } else { Anon::New }, ..n }, &mut vec![]) } }
            if let Some(g) = &sig.generics {
                self.bounds_formed(&g.bounds[g.around.as_ref().map_or(0, |a| a.gen_.bounds.len())..], n);
                self.lasting_formed(&g.lasting[g.around.as_ref().map_or(0, |a| a.gen_.lasting.len())..], n);
            }
            return self.diags.is_empty() && self.l.all_allowed();
        }
        self.l.region(NONE);
        self.l.pool.push(ALWAYS);
        if let Header::Fields(s, g) = of {
            // The rest follows by itself.
            let facts = self.facts(self.sym);
            if !facts.lasting.iter().any(|l| l.1 < FIRST) && !facts.longer.iter().any(|l| l.1 < FIRST) && !self.tt.demanded(&g.bounds) && !g.lasting.iter().any(|l| self.tt.is_bounded(&l.0)) && !self.derives_some(s) && !s.fields.iter().chain(s.variants.iter().flatten().flat_map(|v| &v.fields)).any(|f| self.tt.is_bounded(&f.ty)) { return true }
        }
        let g = match of { Header::Impl(s) => &s.around.gen_, Header::Block(a) => &a.gen_, Header::Trait(t) => &t.around.gen_, Header::Fields(_, g) => g, Header::Function(_) => return true };
        if g.lives.len() + self.tt.params.len() > MAX_LIVES {
            self.diags.push(diag("unsupported", at.0, at.1, "a declaration with so many lifetimes and types is not supported".into()));
            return false;
        }
        // `Self::A` gets its number where it is first met.
        if let Header::Trait(t) = of { for a in &t.assoc { let own = generic::own_type(self.tt, self.sym, &a.name); let _ = self.tt.resolve_unsized(&own); } }
        for _ in 0..g.lives.len() { let r = self.l.outer(NONE); self.lives.push(r) }
        for _ in 0..self.tt.params.len() { let r = self.l.outer(NONE); self.rigid.push(r) }
        let (named, env) = (self.lives.clone(), self.tt.frame.env.clone());
        let types: Vec<Vec<u32>> = env.iter().map(|t| if is_param(*t) { self.rigid_run(*t) } else { vec![] }).collect();
        let known = Names { of: self.sym, env: &env, named: &named, types: &types, calls: false, own: false, anon: Anon::New, sound: true, at: (0, 0), hidden: None };
        let n = Names { at, own: true, ..known };
        self.relies(Some(g), known);
        self.promised(&self.tt.frame.bounds[..g.bounds.len().min(self.tt.frame.bounds.len())]);
        match of {
            Header::Impl(s) => self.fits_trait(s, known, at),
            Header::Block(a) => {
                self.annotate(&a.this, ERR, known, &mut vec![]);
                self.l.allow();
                self.agree_early(at);
                self.strict = true;
                if self.tt.is_bounded(&a.this) { self.annotate(&a.this, ERR, n, &mut vec![]) }
                self.bounds_formed(&g.bounds, n);
                self.lasting_formed(&g.lasting, n)
            }
            Header::Trait(t) => {
                self.l.allow();
                self.agree_early(at);
                self.strict = true;
                self.bounds_formed(&g.bounds[1..], n);
                self.lasting_formed(&g.lasting, n);
                for s in &t.supers { self.bound_formed(&Type::Param(0), s, n) }
                for a in &t.assoc {
                    let this = generic::own_type(self.tt, self.sym, &a.name);
                    for b in &a.bounds { self.bound_formed(&this, b, n) }
                }
            }
            Header::Fields(s, _) => {
                let (facts, last) = (self.facts(self.sym), |l: &Lt| *l < FIRST);
                for (a, b) in facts.longer.iter().filter(|l| !last(&l.1)) { let [a, b] = [*a, *b].map(|l| self.life(l, &named)); self.l.flow(a, b, at) }
                for (t, l) in facts.lasting.iter().filter(|l| !last(&l.1)) {
                    let (l, mut run) = (self.life(*l, &named), vec![]);
                    self.annotate(t, ERR, Names { sound: false, ..known }, &mut run);
                    for r in run { self.l.flow(r, l, at) }
                }
                self.l.allow();
                self.agree_early(at);
                self.strict = true;
                for f in s.fields.iter().chain(s.variants.iter().flatten().flat_map(|v| &v.fields)) {
                    let mut run = vec![];
                    self.annotate(&f.ty, ERR, n, &mut run);
                    if self.derives_some(s) {
                        // What is derived does it with each field.
                        let (t, all): (_, Vec<Known>) = (self.in_place(&f.ty, n), Known::ALL.into_iter().filter(|k| s.derives & k.bit() != 0).collect());
                        self.by_hand(t, &mut &run[..], &all, at, 0)
                    }
                }
                self.bounds_formed(&g.bounds, n);
                self.lasting_formed(&g.lasting, n)
            }
            Header::Function(_) => {}
        }
        self.diags.is_empty() && self.l.all_allowed()
    }
    /// What the header asks for by itself, now that all is known which it may rely on.
    fn agree_early(&mut self, at: (u32, u32)) { for (a, b) in std::mem::take(&mut self.early) { self.equate(&[a], &[b], at) } }
    /// See `asks_more`.
    pub(super) fn method_asks(&mut self, m: &Method<'_, 's>) -> Option<String> {
        let (a, b) = (&m.s.around.gen_, self.tt.generics_of(m.is.of)?);
        let (g, h) = (m.f.generics.as_deref()?, m.w.generics.as_deref());
        let (outlives, lasting, bounds) = (&g.outlives[a.outlives.len()..], &g.lasting[a.lasting.len()..], &g.bounds[a.bounds.len()..]);
        let says = |b: &Bound| !b.of.lives.is_empty() || b.of.parts().chain([&b.ty]).any(|t| !matches!(t, Type::Param(_) | Type::Prim(_)));
        if outlives.is_empty() && lasting.is_empty() && !bounds.iter().any(says) { return None }
        self.l.region(NONE);
        self.l.pool.push(ALWAYS);
        let more = h.map_or(0, |h| h.lives.len() - b.lives.len());
        if g.lives.len() + more + self.tt.params.len() > MAX_LIVES { self.diags.push(diag("unsupported", 0, 0, "a function with so many lifetimes and types is not supported".into())); return None }
        for _ in 0..g.lives.len() { let r = self.l.outer(NONE); self.lives.push(r) }
        // `T::A` gets its number where it is first met.
        for (t, _) in lasting { let _ = self.tt.inside(self.sym, m.here.to_vec(), |tt| tt.resolve_unsized(t)); }
        for l in h.iter().flat_map(|h| &h.lasting) { let _ = self.tt.inside(m.of, m.there.to_vec(), |tt| tt.resolve_unsized(&l.0)); }
        for _ in 0..self.tt.params.len() { let r = self.l.outer(NONE); self.rigid.push(r) }
        let named = self.lives.clone();
        let types: Vec<Vec<u32>> = m.here.iter().map(|t| if is_param(*t) { self.rigid_run(*t) } else { vec![] }).collect();
        let n = Names { of: self.sym, env: m.here, named: &named, types: &types, calls: false, own: true, anon: Anon::New, sound: true, at: (0, 0), hidden: None };
        self.relies(Some(a), n);
        // Whoever calls it has such types.
        for t in m.f.params.iter().chain([&m.f.ret]) { self.annotate(t, ERR, Names { own: false, ..n }, &mut vec![]) }
        let this = self.in_place(&m.s.around.this, n);
        let mut run = vec![];
        // Rust relies on what the header of the `impl` implies only as far as the function has such types.
        let quiet = Names { sound: false, ..n };
        self.annotate(&m.s.around.this, this, quiet, &mut run);
        let mut runs = self.runs_of(run, Some(&m.s.of), m.is, quiet);
        if let Some(h) = h {
            let mut theirs = runs.split_off(m.is.args.len()).concat();
            theirs.extend((0..more).map(|i| m.lives.iter().find(|l| l.1 == i).map_or(NONE, |l| named[a.lives.len() + l.0])));
            for l in &mut theirs { if *l == NONE { *l = self.l.outer(NONE) } }
            for t in &m.there[m.is.args.len()..] { let r = self.rigid_run(*t); runs.push(r) }
            let there = Scope { of: m.of, env: m.there.to_vec(), named: theirs, types: runs, anon: Anon::New, hidden: None };
            for o in &h.outlives[b.outlives.len()..] { self.longer(o, there.names((0, 0))) }
            self.promises.push((&h.bounds[b.bounds.len()..], there.clone()));
            for l in &h.lasting[b.lasting.len()..] { self.relies_on(l, there.names((0, 0))) }
        }
        self.promised(self.tt.frame.bounds);
        self.l.allow();
        self.strict = true;
        let life = |l: Lt| if l == crate::written::STATIC { "'static".to_string() } else { g.lives.get((l.max(FIRST) - FIRST) as usize).map_or("'_".into(), |n| n.to_string()) };
        let shown = |t: &Type| { let mut out = String::new(); t.write_named(&mut out, &g.types); out };
        for o in outlives { self.longer(o, n); if !self.l.all_allowed() { return Some(format!("{}: {}", life(o.0), life(o.1))) } }
        for l in lasting { self.lasts_as_long(l, n); if !self.l.all_allowed() { return Some(format!("{}: {}", shown(&l.0), life(l.1))) } }
        // Those of `for<'a>` are new ones that nothing is known of.
        for b in bounds { self.bound(b, Names { own: false, ..n }, 0); if !self.l.all_allowed() || self.diags.pop_if(|d| d.code == "wrong-lifetime").is_some() { return Some(format!("{}: {}", shown(&b.ty), b.of.name)) } }
        None
    }
    fn derives_some(&self, s: &StructSig) -> bool { s.derives != 0 && self.tt.custom_for_some() }
    fn fits_trait(&mut self, s: &ImplSig, known: Names, at: (u32, u32)) {
        let (this, mut run) = (self.in_place(&s.around.this, known), vec![]);
        // The types in the header are well formed for whoever uses it.
        self.annotate(&s.around.this, this, known, &mut run);
        let Ok((is, _)) = self.tt.inside(self.sym, known.env.to_vec(), |tt| tt.trait_ref(this, &s.of)) else { return self.told_elsewhere(at) };
        let runs = self.runs_of(run, Some(&s.of), &is, known);
        self.l.allow();
        self.agree_early(at);
        self.strict = true;
        let n = Names { at, own: true, ..known };
        self.bounds_formed(&s.around.gen_.bounds, n);
        self.lasting_formed(&s.around.gen_.lasting, n);
        for t in s.of.args.iter().chain([&s.around.this]) { if self.tt.is_bounded(t) { self.annotate(t, ERR, n, &mut vec![]) } }
        let Some(t) = self.tt.trait_sig(is.of) else { return self.unknown(at) };
        let theirs = Names { of: is.of, env: &is.args, named: &runs[is.args.len()], types: &runs, sound: false, at, ..known };
        // For a type with lifetimes of its own, only what is needed must be written here again.
        if !crate::families::is_family(&s.of.name) { self.outlive(Some(&t.around.gen_), theirs) }
        for s in t.supers.iter().filter(|s| !crate::families::is_family(&s.name)) { self.holds(&Type::Param(0), s, theirs, 0) }
        for b in t.around.gen_.bounds.iter().skip(1) { self.bound(b, theirs, 0) }
        for (name, ty) in &s.assoc {
            let mut run = vec![];
            self.annotate(ty, ERR, n, &mut run);
            let this = generic::own_type(self.tt, is.of, name);
            for a in t.assoc.iter().filter(|a| a.name == *name) {
                for b in &a.bounds { self.holds(&this, b, theirs, 0) }
                for l in &a.lives { let l = self.life(*l, theirs.named); for r in &run { self.l.flow(*r, l, at) } }
            }
        }
    }
    /// The same for `T: 'a`.
    fn lasting_formed(&mut self, all: &[(Type, Lt)], n: Names) { for (t, _) in all { if self.tt.is_bounded(t) { self.annotate(t, ERR, n, &mut vec![]) } } }
    fn bounds_formed(&mut self, bounds: &[Bound], n: Names) { for b in bounds { self.bound_formed(&b.ty, &b.of, n) } }
    /// The types in a bound do what they must, by what is known so far.
    pub(super) fn bound_formed(&mut self, ty: &Type, by: &TraitRef, n: Names) {
        if !self.tt.demands_by(by, is_std(n.of)) && !self.tt.demands(ty, is_std(n.of)) { return }
        let (this, mut run) = (self.in_place(ty, n), vec![]);
        self.annotate(ty, this, n, &mut run);
        self.trait_formed(this, run, by, n);
    }
    /// The same for a trait that something of type `this` has.
    pub(super) fn trait_formed(&mut self, this: Tv, run: Vec<u32>, by: &TraitRef, n: Names) {
        let Ok((is, _)) = self.tt.inside(n.of, n.env.to_vec(), |tt| tt.trait_ref(this, by)) else {
            // That is reported where the bound stands.
            return self.told_elsewhere(n.at);
        };
        let runs = self.runs_of(run, Some(by), &is, n);
        for a in &by.assoc { self.annotate(&a.1, ERR, n, &mut vec![]) }
        self.header_asks(&is, &runs, n.at)
    }
    /// The `where` of a type with lifetimes of its own holds wherever it is named: a header may rely on it, and a body must see to it.
    pub(super) fn family_asks(&mut self, ty: &Type, by: &TraitRef, n: Names) {
        if !self.tt.demands_by(by, is_std(n.of)) { return }
        let (this, mut run) = (self.in_place(ty, n), vec![]);
        self.annotate(ty, this, n, &mut run);
        let Ok((is, _)) = self.tt.inside(n.of, n.env.to_vec(), |tt| tt.trait_ref(this, by)) else { return self.told_elsewhere(n.at) };
        let Some(t) = self.tt.trait_sig(is.of) else { return };
        let runs = self.runs_of(run, Some(by), &is, n);
        self.outlive(Some(&t.around.gen_), Names { of: is.of, env: &is.args, named: &runs[is.args.len()], types: &runs, calls: false, own: false, anon: Anon::New, sound: false, at: n.at, hidden: None });
    }
    /// What the header of a trait demands of its arguments.
    fn header_asks(&mut self, is: &Trait, runs: &[Vec<u32>], at: (u32, u32)) {
        let Some(t) = self.tt.trait_sig(is.of).filter(|_| !is_std(is.of)) else { return };
        let n = Names { of: is.of, env: &is.args, named: &runs[is.args.len()], types: runs, calls: false, own: false, anon: Anon::New, sound: false, at, hidden: None };
        self.outlive(Some(&t.around.gen_), n);
        for b in &t.around.gen_.bounds[1..] { self.bound(b, n, 0) }
    }
    /// The first two of which one must last as long as the other, although the header does not say so.
    pub(super) fn unsaid(&self) -> Option<(String, String)> {
        let name = |r: u32| -> Option<String> {
            if r == ALWAYS { return Some("'static".into()) }
            if let Some(i) = self.lives.iter().position(|l| *l == r) { return self.tt.generics_of(self.sym)?.lives.get(i).map(|n| n.to_string()) }
            let i = self.rigid.iter().position(|l| *l == r)?;
            Some(self.tt.show(&self.tt.vars, PARAM + i as u32))
        };
        self.l.passed().iter().find_map(|(a, b, _)| Some((name(*a)?, name(*b)?)))
    }
}
