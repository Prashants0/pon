//! The regions in types: one for each lifetime that a value has, in the order of
//! `Types::slots`, and what follows for them when a value becomes another.
use super::loans::{ALWAYS, NOBODY};
use super::*;
use crate::builtin::{Arg, Gives, HOLDER, Needs};
use crate::types::Kind as T;
use crate::instance::is_std;
use crate::written::{NEW_LIFE, ANON, BOUND, FIRST, LINK, Lt, STATIC, TraitRef};
use std::sync::Arc;

/// The regions of a value: `n` of them in `Loans::pool`, from `at` on.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) struct Val { pub at: u32, pub n: u32 }
/// Of something without lifetimes, or that nothing reaches.
pub(super) const NO: Val = Val { at: 0, n: 0 };
/// Of a text that lasts for ever.
pub(super) const EVER: Val = Val { at: 0, n: 1 };
/// Those of the library that keep in Rust what a trait says of a type with their lifetime, so that this cannot become shorter.
const FIXED: [&str; 18] = ["Lines", "Split", "SplitN", "SplitWhitespace", "SplitTerminator", "SplitInclusive", "RSplit", "RSplitN", "RSplitTerminator", "MatchIndices", "Matches", "RMatchIndices",
    "RMatches", "BTreeUnion", "BTreeDifference", "BTreeSymmetricDifference", "SplitPaths", "Formatter"];

impl Val {
    pub fn sub(self, from: usize, n: usize) -> Val { if n == 0 || self.n == 0 { NO } else { Val { at: self.at + from as u32, n: n as u32 } } }
    /// All but the first, which for a reference are those of what it leads to.
    pub fn inner(self) -> Val { self.sub(1, self.n.saturating_sub(1) as usize) }
}

/// How a lifetime in a type may change when a value becomes one of the same type with others.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Way {
    /// It may get shorter.
    Along,
    /// It may get longer: that of something that a function is given.
    Against,
    /// It stays the same.
    Both,
}
impl Way {
    fn turned(self) -> Way { match self { Way::Along => Way::Against, Way::Against => Way::Along, w => w } }
    /// The way of what stands for the parameter `k` in something that changes like this.
    fn of(self, [along, against]: [u64; 2], k: usize) -> Way {
        match (along >> k & 1, against >> k & 1) { (1, 1) => Way::Both, (0, 1) => self.turned(), _ => self }
    }
    fn mark(self, [along, against]: &mut [u64; 2], k: usize) { *along |= ((self != Way::Against) as u64) << k; *against |= ((self != Way::Along) as u64) << k }
}

/// What the declaration of a struct or enum says about its lifetimes and type parameters.
#[derive(Default, PartialEq)]
pub(crate) struct Facts {
    /// Those that are used along, and those that are used against, as bits. What can be written with is both.
    lives: [u64; 2],
    types: [u64; 2],
    /// The first of these lasts at least as long as the second.
    pub longer: Vec<(Lt, Lt)>,
    /// The same for all that is in a type: a parameter, or an associated type of one.
    pub lasting: Vec<(Type, Lt)>,
}

#[derive(Clone, Copy)]
pub(super) enum Anon {
    /// A new one for each.
    New,
    Is(u32),
    /// Each is one of the header, for this parameter.
    Outer(u32),
    /// A new one for each call.
    Each,
    /// One that the type of a function declares itself.
    Own,
}
/// What lifetimes and type parameters stand for where a type is written.
#[derive(Clone, Copy)]
pub(super) struct Names<'n> {
    /// The declaration that it is written in, and the types of its parameters.
    pub of: SymId,
    pub env: &'n [Tv],
    pub named: &'n [u32],
    /// The regions in each of those types.
    pub types: &'n [Vec<u32>],
    /// The lifetimes that a bound declares for itself are new ones for each call.
    pub calls: bool,
    /// They are those of a function type in the type that is looked at.
    pub own: bool,
    /// For those that are not written.
    pub anon: Anon,
    /// References last no longer than what they lead to: note that.
    pub sound: bool,
    pub at: (u32, u32),
    /// The lifetimes that the parameters of a function leave out which is called, for what it hides in its result.
    /// None: the function is this one.
    pub hidden: Option<&'n [u32]>,
}

impl Flow<'_, '_, '_> {
    /// New regions for a value of type `t`.
    pub(super) fn fresh(&mut self, t: Tv, owner: u32) -> Val {
        if !self.full || t < STRUCT { return NO }
        let n = self.tt.slots(&self.tt.vars, t);
        let v = self.regions_for(n, owner);
        if self.tt.hides { self.hush(t, &self.regions_of(v).to_vec()) }
        v
    }
    /// Those of the regions `run` of a type which nobody asks for that uses such a value.
    pub(super) fn hush(&mut self, t: Tv, run: &[u32]) {
        if run.is_empty() { return }
        let mut quiet = vec![];
        self.each_slot(t, &mut 0, Way::Along, &mut |f, i, _| if f.quiet { quiet.push(i) });
        for i in quiet { if let Some(r) = run.get(i) { self.l.hush(*r) } }
    }
    /// Which regions of what a function hides nobody asks for, as its bounds say how long it lasts. `t` is its type.
    pub(super) fn veil(&mut self, t: Tv) -> Rc<[bool]> {
        if let Some(v) = self.veils.iter().find(|v| v.0 == t) { return v.1.clone() }
        let v: Rc<[bool]> = self.new_veil(t).unwrap_or_default().into();
        self.veils.push((t, v.clone()));
        v
    }
    fn new_veil(&mut self, t: Tv) -> Option<Vec<bool>> {
        let p = self.tt.params.get(t.checked_sub(PARAM)? as usize)?;
        // Of `<&'a T as Trait>::Name` that lasts for ever nobody needs the `'a`.
        if let Some((is, own)) = p.of.as_ref().filter(|_| p.hidden.is_none()) {
            let last = self.tt.trait_sig(is.of)?.assoc.iter().find(|a| a.name == *own)?.lives.contains(&STATIC);
            return last.then(|| vec![true; self.slots(t)]);
        }
        let ((of, env, k), lives) = (p.hidden.clone()?, p.lives as usize);
        let Some(Sig::Fn(f)) = self.tt.sigs.signature(of) else { return None };
        let g = f.generics.as_ref()?;
        let mut all = g.lasting.iter().filter(|l| l.0 == Type::Opaque(k)).map(|l| l.1);
        let last = all.next()?;
        if last != STATIC && all.any(|l| l != last) { return None }
        let left_out = lives.checked_sub(g.lives.len())?;
        // What the bounds mention may be in what it gives.
        let (mut met, mut types, mut nested) = (vec![], 0u64, false);
        for t in g.opaque.get(k as usize)?.iter().flat_map(TraitRef::parts) {
            self.tt.inside(of, env.clone(), |tt| tt.lifetimes(t, &mut met));
            t.walk(&mut |t| match t { Type::Param(i) => types |= 1 << i, Type::Opaque(_) => nested = true, _ => {} });
        }
        if nested { return None }
        for b in &g.opaque[k as usize] { met.extend(&b.lives) }
        // The lifetime in the bound itself is asked for.
        let own = match last {
            STATIC => NONE as usize,
            ANON => self.tt.inside(of, env.clone(), |tt| tt.elided(f).ok().map(|(i, l)| if l == ANON { tt.left_out(&f.params[..i]) } else { left_out + (l - FIRST) as usize }))?,
            l => left_out + (l - FIRST) as usize,
        };
        let mut veil: Vec<bool> = (0..lives).map(|i| i != own && !met.contains(&if i < left_out { ANON } else { FIRST + (i - left_out) as Lt })).collect();
        for (i, t) in env.iter().enumerate() { veil.extend(std::iter::repeat_n(types >> i & 1 == 0, self.slots(*t))) }
        Some(veil)
    }
    pub(super) fn regions_for(&mut self, n: usize, owner: u32) -> Val {
        if n == 0 { return NO }
        let at = self.l.pool.len() as u32;
        for _ in 0..n { let r = self.l.region(owner); self.l.pool.push(r) }
        Val { at, n: n as u32 }
    }
    pub(super) fn pooled(&mut self, regions: &[u32]) -> Val {
        if regions.is_empty() { return NO }
        self.l.pool.extend_from_slice(regions);
        Val { at: (self.l.pool.len() - regions.len()) as u32, n: regions.len() as u32 }
    }
    pub(super) fn regions_of(&self, v: Val) -> &[u32] { &self.l.pool[v.at as usize..][..v.n as usize] }
    pub(super) fn slots(&self, t: Tv) -> usize { self.tt.slots(&self.tt.vars, t) }

    pub(super) fn uses(&mut self, v: Val, at: (u32, u32)) {
        for i in 0..v.n { let r = self.l.pool[(v.at + i) as usize]; if !self.l.is_quiet(r) { self.event(Event::Use(r, at)) } }
    }
    /// The value gets regions that are its own.
    pub(super) fn defines(&mut self, v: Val) { for i in 0..v.n { self.event(Event::Def(self.l.pool[(v.at + i) as usize])) } }

    /// A value of type `t` with the regions `from` can be one with those in `to`.
    /// `both`: and the other way round, because something can be written there.
    pub(super) fn relate(&mut self, from: Val, to: Val, t: Tv, both: bool, at: (u32, u32)) {
        if from.n == 0 && to.n == 0 || self.dead || !self.full { return }
        if from.n != to.n || from.n as usize != self.slots(t) {
            // The type has none, or it is a constant, which `fixed` looks at.
            if self.slots(t) == 0 || self.sym.0 == NONE || self.within.as_ref().is_some_and(|w| w.record) { return }
            // In the library it may be made of an address.
            if from == NO && is_std(self.sym) { return }
            return self.involved(at);
        }
        let edge = |f: &mut Self, i: usize, way: Way| {
            let Some((a, b)) = f.regions_of(from).get(i).copied().zip(f.regions_of(to).get(i).copied()) else { return };
            if way != Way::Against { f.l.flow(a, b, at) }
            if way != Way::Along { f.l.flow(b, a, at) }
        };
        self.each_slot(t, &mut 0, if both { Way::Both } else { Way::Along }, &mut |f, i, way| edge(f, i, way));
    }
    /// How long the value of a `dyn` lasts may be said shorter even behind a `&mut`, as nobody can put another one there.
    /// That happens to the value `v` of a node where its type is known before.
    pub(super) fn shorter(&mut self, id: u32, v: Val) -> Val {
        if !self.full || self.dead || v.n < 2 { return v }
        let (t, at) = (self.c.ty(id), self.span(id));
        if self.tt.kind(t) != Some(T::RefMut) || !self.tt.is_object(self.behind_type(t)) || self.c.stay.contains(&id) { return v }
        let new = self.fresh(t, NONE);
        self.defines(new);
        self.uses(v, at);
        for (i, (from, to)) in self.regions_of(v).to_vec().into_iter().zip(self.regions_of(new).to_vec()).enumerate() {
            self.l.flow(from, to, at);
            if i > 1 { self.l.flow(to, from, at) }
        }
        new
    }
    /// Go through the lifetimes in a type, with the way in which each may change.
    pub(super) fn each_slot(&mut self, t: Tv, i: &mut usize, mut way: Way, f: &mut impl FnMut(&mut Self, usize, Way)) {
        let mut t = self.tt.vars.settle(t);
        while let Some(d) = self.tt.get(t) {
            match d.kind {
                T::RefStr => { f(self, *i, way); *i += 1; return }
                T::Str | T::String | T::Fault => return,
                T::Ref | T::RefMut => { f(self, *i, way); *i += 1; if d.kind == T::RefMut { way = Way::Both } }
                k if k.is_compound() => {
                    for p in self.tt.parts_of(d).to_vec() { self.each_slot(p, i, way, f) }
                    return;
                }
                _ => {}
            }
            t = self.tt.vars.settle(d.elem);
        }
        if is_param(t) {
            // Nothing is known of how others change.
            let n = self.slots(t);
            let hidden = self.tt.is_opaque(t);
            // How long an associated type lasts, only its own region says.
            let veil = if hidden { Some(self.veil(t)) } else { None };
            for k in 0..n {
                self.quiet = veil.as_ref().is_some_and(|v| v.get(k) == Some(&true));
                if k == 0 || hidden || !self.only_kept { f(self, *i, if n > 1 || hidden { Way::Both } else { way }) }
                *i += 1
            }
            self.quiet = false;
            return;
        }
        let Some(s) = self.tt.as_struct(t) else { return };
        let (sym, lives, args) = (s.sym, s.lives, s.args.clone());
        if s.object {
            // Of what it is about nothing can be another.
            let all = s.closure.map_or(args, |c| { let c = &self.tt.closures[c as usize]; vec![c.params, c.ret] });
            for k in 0..lives { f(self, *i, if k == 0 { way } else { Way::Both }); *i += 1 }
            for t in all { self.each_slot(t, i, Way::Both, f) }
            return;
        }
        if let Some(c) = s.closure {
            // The type of a closure or a function is that of one only. A pointer to a function can be used as
            // one that takes more: what it is given goes the other way.
            if args.is_empty() { way = Way::Both }
            let c = &self.tt.closures[c as usize];
            let all: Vec<Tv> = self.tt.fields_of(s).iter().map(|f| f.ty).chain([c.params, c.ret]).collect();
            let signature = self.only_kept && args.is_empty() && !self.of_types(t);
            for (k, t) in all.iter().enumerate() {
                if signature && k + 2 >= all.len() { *i += self.slots(*t); continue }
                self.each_slot(*t, i, if k == all.len() - 2 { way.turned() } else { way }, f)
            }
            return;
        }
        if lives == 0 && args.is_empty() { return }
        let facts = self.facts(sym);
        for k in 0..lives { f(self, *i, way.of(facts.lives, k as usize)); *i += 1 }
        for (k, a) in args.iter().enumerate() { self.each_slot(*a, i, way.of(facts.types, k), f) }
    }

    /// Is this a function by its name whose own type arguments have lifetimes? They are a part of its type.
    fn of_types(&self, t: Tv) -> bool {
        let Some(i) = self.c.inner.iter().find(|i| i.named && self.tt.vars.settle(i.ty) == t) else { return false };
        self.c.calls.iter().find(|c| c.node == i.body).is_some_and(|c| c.env.iter().any(|t| self.slots(*t) > 0))
    }
    fn written_part(&self, t: Tv, i: usize) -> Tv {
        let t = self.tt.vars.settle(t);
        if let Some(s) = self.tt.as_struct(t) { return s.args.get(i).copied().unwrap_or(ERR) }
        self.tt.get(t).map_or(ERR, |d| if d.kind.is_compound() { self.tt.parts_of(d).get(i).copied().unwrap_or(ERR) } else { d.elem })
    }
    /// What the parameters in `t` stand for if it is the type `is`.
    fn stand_for(&self, t: &Type, is: Tv, std: bool, all: &mut [Tv]) {
        if is == ERR { return }
        let t = &*crate::instance::expand_alias(self.tt.sigs, std, t);
        let parts: Vec<&Type> = match t {
            Type::Param(i) => { if let Some(a) = all.get_mut(*i as usize) { *a = is } return }
            Type::Ref(_, t) | Type::RefMut(_, t) | Type::Slice(t) | Type::Vec(t) | Type::Option(t) => vec![t],
            Type::Array(a) => vec![&a.0],
            Type::Tuple(parts) => parts.iter().collect(),
            Type::Result(both) => vec![&both.0, &both.1],
            Type::Of(of) => of.args.iter().collect(),
            Type::Pointer(of) => of.parts().collect(),
            Type::Dyn(of) => self.tt.object_parts(&of.0),
            _ => return,
        };
        for (i, p) in parts.into_iter().enumerate() { self.stand_for(p, self.written_part(is, i), std, all) }
    }
    /// The regions in a type as it is written. `as_`: the type that it is, if a part of it may be
    /// left open.
    pub(super) fn annotate(&mut self, t: &Type, as_: Tv, n: Names, out: &mut Vec<u32>) {
        let part = |f: &Self, i: usize| f.written_part(as_, i);
        match t {
            Type::Ref(l, inner) | Type::RefMut(l, inner) => {
                let r = self.named(*l, n);
                let from = out.len();
                out.push(r);
                match &**inner {
                    Type::Dyn(of) if of.1 == LINK => {
                        // In a body, what is not written is not said to be the same.
                        let r = if self.in_body && *l == ANON { self.l.region(NONE) } else { r };
                        self.object_run(&of.0, r, part(self, 0), n, out)
                    }
                    _ => self.annotate(inner, part(self, 0), n, out),
                }
                // Nothing is asked of what mentions a lifetime that a function type declares.
                if n.sound && !self.only_ever && !out[from..].contains(&NOBODY) { for i in from + 1..out.len() { self.l.flow(out[i], r, n.at) } }
                // Of one that is not written nothing is known, so only what lasts for ever is sure to last as long.
                if n.sound && self.strict { self.behind_each(inner, if *l == ANON && matches!(n.anon, Anon::New) { ALWAYS } else { r }, n) }
            }
            Type::Slice(t) | Type::Vec(t) | Type::Option(t) => self.annotate(t, part(self, 0), n, out),
            Type::Array(a) => self.annotate(&a.0, part(self, 0), n, out),
            Type::Tuple(parts) => for (i, p) in parts.iter().enumerate() { self.annotate(p, part(self, i), n, out) },
            Type::Result(both) => { self.annotate(&both.0, part(self, 0), n, out); self.annotate(&both.1, part(self, 1), n, out) }
            Type::Named(name) => self.declared(name, &[], (&[], &[]), vec![], n, out),
            Type::Of(of) => {
                // Those of an alias are somewhere in what it stands for.
                let mut are: Vec<Tv> = (0..of.args.len()).map(|i| part(self, i)).collect();
                if let Some((sym, Sig::Alias(a))) = self.tt.sigs.look(&of.name, is_std(n.of)) { are.fill(ERR); if of.args.iter().any(|a| a.open() > 0) { self.stand_for(&a.ty, as_, is_std(sym), &mut are) } }
                let args = of.args.iter().zip(are.iter().copied()).map(|(a, is)| { let mut run = vec![]; self.annotate(a, is, n, &mut run); run }).collect();
                self.declared(&of.name, &of.lives, (&of.args, &are), args, n, out)
            }
            Type::Param(i) => out.extend(n.types.get(*i as usize).into_iter().flatten()),
            Type::Pointer(of) => {
                let from = out.len();
                for (i, p) in of.parts().enumerate() { self.annotate(p, part(self, i), Names { calls: false, own: true, anon: Anon::Own, ..n }, out) }
                nobodys(&mut out[from..])
            }
            // One that is not written is found out, and is not new for each call.
            Type::Dyn(of) => { let r = if of.1 == ANON && matches!(n.anon, Anon::Each) && !of.2.iter().any(|m| **m == *NEW_LIFE) { ALWAYS } else { self.named(of.1, n) }; self.object_run(&of.0, r, as_, n, out) }
            Type::Assoc(a) => {
                if self.strict && n.sound {
                    let (this, mut run) = (self.in_place(&a.0, n), vec![]);
                    self.annotate(&a.0, this, n, &mut run);
                    if let Some(of) = &a.1 { self.trait_formed(this, run, of, n) }
                } else if n.sound && let Some(of) = a.1.as_ref().filter(|of| crate::families::is_family(&of.name)) { self.family_asks(&a.0, of, n) }
                // It must have the trait for these very lifetimes.
                if n.sound && (self.strict || !self.l.is_open()) && let Some(of) = &a.1 && self.tt.picks(&a.0, of, is_std(n.of)) { self.holds(&a.0, of, Names { sound: false, own: n.own && !matches!(n.anon, Anon::Own), ..n }, 0) }
                let run = self.projection(a, n);
                out.extend(run)
            }
            Type::Opaque(k) => if let Some(anon) = n.hidden { self.hidden_run(*k, anon, n, out) } else { out.extend(self.hides.get(*k as usize).into_iter().flatten()) },
            Type::Open if as_ != ERR => { let run = self.new_run(as_); out.extend(run) }
            _ => {}
        }
    }
    /// Behind a reference that lasts for `r`, `X::Name<'_>` in the type of a function asks that `X` lasts as long. That does not
    /// follow from the reference, as it does for all else.
    fn behind_each(&mut self, t: &Type, r: u32, n: Names) {
        let mut all = vec![];
        t.walk(&mut |t| {
            let of = match t { Type::Pointer(of) => of, Type::Dyn(of) if of.0.is_call() => &of.0, _ => return };
            for p in of.parts() { p.walk(&mut |t| if let Type::Assoc(a) = t && a.1.as_ref().is_some_and(|of| of.lives.iter().any(|l| *l == ANON || *l >= BOUND)) { all.push(t.clone()) }) }
        });
        for t in all {
            t.walk(&mut |t| if let Type::Param(i) = t { for of in n.types.get(*i as usize).into_iter().flatten() { self.l.flow(*of, r, n.at) } });
            for l in t.lifetimes().into_iter().filter(|l| (FIRST..LINK).contains(l)) { let l = self.life(l, n.named); self.l.flow(l, r, n.at) }
        }
    }
    /// The same for what a function hides that is called: `anon` are the lifetimes that its parameters leave out.
    fn hidden_run(&mut self, k: u8, anon: &[u32], n: Names, out: &mut Vec<u32>) {
        let Ok(is) = self.tt.inside(n.of, n.env.to_vec(), |tt| tt.resolve(&Type::Opaque(k), "", At::Fn)) else { return };
        let all = anon.iter().chain(n.named).chain(n.types.iter().flatten()).copied();
        if !self.tt.params.get(is.wrapping_sub(PARAM) as usize).is_some_and(|p| p.hidden.is_some()) {
            // The function calls itself. What of all this is where is not known.
            let all: Vec<u32> = all.collect();
            for _ in 0..self.slots(is) {
                let r = self.l.region(NONE);
                for a in &all { self.l.flow(*a, r, n.at); self.l.flow(r, *a, n.at) }
                out.push(r);
            }
            return;
        }
        // It has all of them in its type. One that nobody asks for is another here, which is the same but for that.
        let (all, veil): (Vec<u32>, _) = (all.collect(), self.veil(is));
        for (i, r) in all.into_iter().enumerate() {
            let r = if veil.get(i) != Some(&true) || r >= EACH { r } else { self.hushed(r, n.at) };
            out.push(r);
        }
    }
    /// The same as this region, but that nobody asks for it.
    pub(super) fn hushed(&mut self, r: u32, at: (u32, u32)) -> u32 {
        let new = self.l.region(NONE);
        self.l.hush(new);
        self.l.flow(r, new, at);
        self.l.flow(new, r, at);
        new
    }
    /// The same for `dyn of`, whose own lifetime is `r`.
    fn object_run(&mut self, of: &TraitRef, r: u32, as_: Tv, n: Names, out: &mut Vec<u32>) {
        out.push(r);
        let lives = self.tt.look_trait(&of.name, is_std(n.of)).map_or(0, |t| self.lives_of(t));
        for i in 0..lives { let l = self.named(of.lives.get(i).copied().unwrap_or(ANON), n); out.push(l) }
        let from = out.len();
        let n = if of.is_call() { Names { calls: false, own: true, anon: Anon::Own, ..n } } else { n };
        for (i, p) in self.tt.object_parts(of).into_iter().enumerate() {
            let is = self.tt.as_struct(self.tt.vars.settle(as_)).and_then(|s| s.args.get(i).copied()).unwrap_or(ERR);
            self.annotate(p, is, n, out)
        }
        if of.is_call() { nobodys(&mut out[from..]) }
    }
    /// The same for the name of a declared type, whose arguments have the regions `args`, and are `are` as far as that is known.
    fn declared(&mut self, name: &str, given: &[Lt], (written, are): (&[Type], &[Tv]), args: Vec<Vec<u32>>, n: Names, out: &mut Vec<u32>) {
        let (sym, count, numbers) = match self.tt.sigs.look(name, is_std(n.of)) {
            Some((sym, Sig::Struct(StructSig { generics: Some(g), .. }) | Sig::Alias(AliasSig { generics: Some(g), .. }))) => (sym, g.lives.len(), Some(g)),
            Some((sym, Sig::Alias(_))) => (sym, 0, None),
            _ => return,
        };
        let types = |f: &mut Self| written.iter().zip(are).enumerate().map(|(i, (a, is))| {
            if *is != ERR { return *is }
            let Some(number) = numbers.and_then(|g| g.type_of(i)) else { return f.in_place(a, n) };
            // One that is a number has no lifetimes.
            f.tt.inside(n.of, n.env.to_vec(), |tt| tt.argument(a, Some(number), "", crate::types::At::Fn)).unwrap_or_else(|_| { f.told_elsewhere(n.at); ERR })
        }).collect::<Vec<Tv>>();
        let named: Vec<u32> = (0..count).map(|i| self.named(given.get(i).copied().unwrap_or(ANON), n)).collect();
        if let Some(Sig::Alias(a)) = self.tt.sigs.signature(sym) {
            // That is an error elsewhere.
            if self.tt.is_itself(sym) { return }
            let env: Vec<Tv> = if n.sound && a.generics.as_ref().is_some_and(|g| !g.types.is_empty()) { types(self) } else { vec![ERR; args.len()] };
            return self.annotate(&a.ty, ERR, Names { of: sym, env: &env, named: &named, types: &args, ..n }, out);
        }
        if n.sound { self.lasting(sym, &named, &args, types, n.at) }
        out.extend(named);
        out.extend(args.into_iter().flatten());
    }
    /// What a declared type demands of its arguments.
    pub(super) fn lasting(&mut self, sym: SymId, named: &[u32], args: &[Vec<u32>], are: impl Fn(&mut Self) -> Vec<Tv>, at: (u32, u32)) {
        if named.is_empty() && args.iter().all(Vec::is_empty) { return }
        let facts = self.facts(sym);
        for &(a, b) in facts.longer.iter().filter(|l| !self.only_ever || l.1 == STATIC).collect::<Vec<_>>() { let [a, b] = [a, b].map(|l| self.life(l, named)); self.l.flow(a, b, at) }
        let env = if facts.lasting.iter().any(|l| if let Type::Param(t) = l.0 { args.get(t as usize).is_some_and(|a| !a.is_empty()) } else { true }) { are(self) } else { vec![] };
        for (t, l) in facts.lasting.iter().filter(|l| !self.only_ever || l.1 == STATIC).collect::<Vec<_>>() {
            let (l, mut run) = (self.life(*l, named), vec![]);
            if let Type::Param(t) = t {
                if let Some(a) = args.get(*t as usize).filter(|a| !a.is_empty()) { run = env.get(*t as usize).map_or(a.clone(), |t| self.kept_in(*t, a)) }
            } else {
                self.annotate(t, ERR, Names { of: sym, env: &env, named, types: args, calls: false, own: false, anon: Anon::New, sound: false, at, hidden: None }, &mut run);
            }
            if !run.contains(&NOBODY) { for r in run { self.l.flow(r, l, at) } }
        }
        // Whoever uses a function sees to how long its types last, but not to which traits they have.
        let bounds = self.tt.bounds_of(sym);
        if bounds.is_empty() || at == (0, 0) || self.only_ever { return }
        let env = are(self);
        let n = Names { of: sym, env: &env, named, types: args, calls: false, own: false, anon: Anon::New, sound: false, at, hidden: None };
        for b in bounds { self.bound(b, n, 0) }
    }
    pub(super) fn named(&mut self, l: Lt, n: Names) -> u32 {
        match l {
            ANON => {
                let r = match n.anon { Anon::Own if !n.own => self.l.any_life(n.at).unwrap_or(ALWAYS), Anon::New | Anon::Own => self.l.region(NONE), Anon::Is(r) => r, Anon::Outer(p) => self.l.outer(p), Anon::Each => { self.each += 1; EACH + self.each - 1 } };
                if let Some(all) = &mut self.left_out { all.push(r) }
                r
            }
            STATIC => ALWAYS,
            l if l >= BOUND && n.own => NOBODY,
            l if l >= BOUND && n.calls => EACH + (l - BOUND) as u32,
            l if l >= BOUND => self.declared_by_bound(l, n.at),
            LINK => ALWAYS,
            l => n.named.get((l - FIRST) as usize).copied().unwrap_or_else(|| { self.unknown(n.at); ALWAYS }),
        }
    }

    /// The region of a lifetime that a bound declares for itself, as in `for<'a> &'a T: Trait`.
    fn declared_by_bound(&mut self, l: Lt, at: (u32, u32)) -> u32 {
        let Some((all, known)) = &self.declared_here else { self.involved(at); return ALWAYS };
        if let Some(r) = known.iter().find(|k| k.0 == l) { return r.1 }
        let all = *all;
        let r = if !all { self.l.region(NONE) } else if let Some(r) = self.l.any_life(at) { r } else {
            self.diags.push(diag("unsupported", at.0, at.1, "this needs too many lifetimes; use a function of its own for a part of it".into()));
            ALWAYS
        };
        if let Some(d) = &mut self.declared_here { d.1.push((l, r)) }
        r
    }

    /// What is known of the lifetimes of a declared type. Types may refer to each other, so
    /// this goes on until nothing changes.
    pub(super) fn facts(&mut self, sym: SymId) -> Arc<Facts> {
        if let Some(f) = self.known.iter().find(|f| f.0 == sym) { return f.1.clone() }
        // Where many types lead to each other each function would find out the same about all of them.
        if let Some(f) = self.tt.sigs.all_facts().get(&sym).cloned() { self.known.push((sym, f.clone())); return f }
        let (from, said) = (self.known.len(), self.diags.len());
        self.known.push((sym, Arc::default()));
        let mut change = true;
        while std::mem::take(&mut change) {
            let mut i = from;
            while i < self.known.len() { change |= self.find_out(i); i += 1 }
            // Those further on are what the first ones are made of.
            if change && self.known.len() > from + 8 { for i in (from..self.known.len()).rev() { self.find_out(i); } }
        }
        if self.diags.len() == said { self.tt.sigs.all_facts().extend(self.known[from..].iter().cloned()) }
        self.known[from].1.clone()
    }
    /// Look at the declaration of one of the `known`. Did that say anything new?
    fn find_out(&mut self, i: usize) -> bool {
        let sym = self.known[i].0;
        let Some(Sig::Struct(s)) = self.tt.sigs.signature(sym) else { return false };
        let mut new = Facts::default();
        // Some of the library do not say in their fields what is in them. Shared access permits writing T through either cell.
        if is_std(sym) {
            let name = self.tt.sigs.name(sym);
            (new.lives, new.types) = ([!0, 0], [!0, matches!(name, "Cell" | "RefCell" | "UnsafeCell" | "RawMut" | "AtomicPtr" | "OnceLock" | "Mutex" | "RwLock" | "LazyLock") as u64]);
            // Neither lifetime of a Scope can be shortened to a single spawn.
            if name == "Scope" { new.lives = [!0; 2]; }
            if FIXED.contains(&name) { (new.lives, new.types) = ([!0; 2], [!0; 2]) }
        }
        if let Some(g) = &s.generics {
            // Longer than any other is for ever.
            let any = |l: Lt| if l >= BOUND { STATIC } else { l };
            for l in g.outlives.iter().filter(|l| l.0 >= FIRST) { add(&mut new.longer, (l.0, any(l.1))) }
            for (t, l) in &g.lasting { self.lasts(&mut new, t, any(*l), is_std(sym)) }
        }
        for f in s.fields.iter().chain(s.variants.iter().flatten().flat_map(|v| &v.fields)) { self.learn(&f.ty, Way::Along, is_std(sym), &mut new) }
        // `T::A::A::..` has no end.
        let endless = new.lasting.len() > 256;
        if endless { self.involved((0, 0)); new.lasting.truncate(256) }
        let is_new = *self.known[i].1 != new;
        if is_new { self.known[i].1 = Arc::new(new) }
        is_new && !endless
    }
    /// Everything in `t` lasts at least as long as `l`.
    fn lasts(&self, new: &mut Facts, t: &Type, l: Lt, std: bool) {
        let (mut lives, mut types) = (vec![], vec![]);
        crate::instance::components(self.tt.sigs, std, t, &mut lives, &mut types);
        if l != STATIC && !(FIRST..LINK).contains(&l) { return }
        for longer in lives { if (FIRST..LINK).contains(&longer) && longer != l { add(&mut new.longer, (longer, l)) } }
        for t in types { add(&mut new.lasting, (t, l)) }
    }
    /// What one field adds to that.
    fn learn(&mut self, t: &Type, way: Way, std: bool, new: &mut Facts) {
        let t = &*crate::instance::expand_alias(self.tt.sigs, std, t);
        let mark = |new: &mut Facts, l: Lt, way: Way| if (FIRST..LINK).contains(&l) { way.mark(&mut new.lives, (l - FIRST) as usize) };
        match t {
            Type::Ref(l, inner) | Type::RefMut(l, inner) => {
                mark(new, *l, if matches!((t, &**inner), (Type::RefMut(..), Type::Dyn(of)) if of.1 == LINK) { Way::Both } else { way });
                // The library's own references for ever are pointers: `Rc` drops what they lead to.
                if !std || *l != STATIC { self.lasts(new, inner, *l, std) }
                self.learn(inner, if matches!(t, Type::RefMut(..)) { Way::Both } else { way }, std, new);
            }
            Type::Slice(t) | Type::Vec(t) | Type::Option(t) => self.learn(t, way, std, new),
            Type::Array(a) => self.learn(&a.0, way, std, new),
            Type::Tuple(parts) => for p in parts { self.learn(p, way, std, new) },
            Type::Result(b) => { self.learn(&b.0, way, std, new); self.learn(&b.1, way, std, new) }
            Type::Param(i) => way.mark(&mut new.types, *i as usize),
            // What a function is given goes the other way.
            Type::Pointer(of) => {
                for p in &of.args { self.learn(p, way.turned(), std, new) }
                for (_, p) in &of.assoc { self.learn(p, way, std, new) }
            }
            // What follows from a type says nothing of how that changes.
            Type::Assoc(a) => {
                // `<&'a T as Trait>::Name` is there only if `T` lasts as long as `'a`.
                for p in std::iter::once(&a.0).chain(a.1.iter().flat_map(TraitRef::parts)) { self.learn(p, Way::Both, std, new) }
                t.walk(&mut |t| if let Type::Param(i) = t { Way::Both.mark(&mut new.types, *i as usize) });
                for l in t.lifetimes() { mark(new, l, Way::Both) }
            }
            Type::Dyn(of) => {
                for p in of.0.parts() { self.learn(p, Way::Both, std, new); p.walk(&mut |t| if let Type::Param(i) = t { Way::Both.mark(&mut new.types, *i as usize) }) }
                if of.1 != LINK { mark(new, of.1, way) }
                for l in of.0.parts().flat_map(Type::lifetimes).chain(of.0.lives.iter().copied()) { mark(new, l, Way::Both) }
            }
            Type::Of(of) => {
                let Some((sym, sig)) = self.tt.sigs.look(&of.name, std) else { return };
                let is_struct = matches!(sig, Sig::Struct(_));
                if is_struct && !self.known.iter().any(|k| k.0 == sym) { self.known.push((sym, Arc::default())) }
                let known = self.known.iter().find(|k| k.0 == sym).map(|k| k.1.clone()).unwrap_or_default();
                // Where nothing is known yet, that comes with the next turn.
                let inner = |known: [u64; 2], i: usize| if !is_struct { Some(Way::Both) } else if (known[0] | known[1]) >> i & 1 == 0 { None } else { Some(way.of(known, i)) };
                for (i, l) in of.lives.iter().enumerate() { if let Some(way) = inner(known.lives, i) { mark(new, *l, way) } }
                let life = |l: Lt| if !(FIRST..LINK).contains(&l) { Some(l) } else { of.lives.get((l - FIRST) as usize).copied() };
                for (a, b) in &known.longer {
                    if let (Some(a), Some(b)) = (life(*a), life(*b)) && (FIRST..LINK).contains(&a) && ((FIRST..LINK).contains(&b) || b == STATIC) && a != b { add(&mut new.longer, (a, b)) }
                }
                for (t, l) in &known.lasting { if let Some(l) = life(*l) { self.lasts(new, &crate::instance::subst_type(t, &of.lives, &of.args), l, std) } }
                for (i, a) in of.args.iter().enumerate() { if let Some(way) = inner(known.types, i) { self.learn(a, way, std, new) } }
            }
            _ => {}
        }
    }

    /// What a built-in method makes of its receiver and arguments, which are the borrows from
    /// `base` on. What the arguments put into the receiver is in it from then on.
    pub(super) fn built_in(&mut self, n: Node, base: usize) -> Val {
        let m = &METHODS[n.op as usize];
        let (val, t) = (self.borrows[base].val, self.borrows[base].ty);
        let (by, inside) = if self.borrows[base].by.is_some() { (self.regions_of(val).first().copied(), val.inner()) } else { (None, val) };
        let known = match m.needs { Needs::Clone => Some(Known::Clone), Needs::Copy => Some(Known::Copy), Needs::Equal => Some(Known::PartialEq), Needs::Order => Some(Known::Ord), Needs::Default => Some(Known::Default), Needs::Show | Needs::ShowError => Some(Known::Debug), _ => None };
        if let Some(k) = known && self.tt.custom_for_some() {
            let (run, at) = (self.regions_of(inside).to_vec(), self.borrows[base].at);
            let parts = self.tt.get(t).filter(|d| matches!(d.kind, T::Option | T::Result) && n.op != crate::builtin::CLONE).map_or(vec![], |d| self.tt.parts_of(d).to_vec());
            // Of `Option` and `Result` it is the value, or for `unwrap` the error.
            let part = if parts.is_empty() { Some((t, 0)) } else if m.needs == Needs::ShowError { parts.get(1).map(|e| (*e, self.slots(parts[0]))) } else { Some((parts[0], 0)) };
            if let Some((mut t, mut from)) = part {
                if matches!(n.op, crate::builtin::CLONED | crate::builtin::COPIED) { (t, from) = (self.behind_type(t), 1) }
                self.by_hand(t, &mut run.get(from..).unwrap_or(&[]), &[k], at, 0);
            }
        }
        let compound = self.tt.is_compound(t);
        // The elements, or the value.
        let elem = if compound { self.part_val(t, 0, inside) } else { inside };
        let elem_t = if compound { self.part_type(t, 0) } else { self.tt.get(t).map_or(ERR, |d| self.tt.vars.settle(d.elem)) };
        for (k, a) in m.args.iter().enumerate() {
            let Some((from, by, at)) = self.borrows.get(base + 1 + k).map(|b| (b.val, b.by, b.at)) else { break };
            match a {
                Arg::Elem => self.relate(from, elem, elem_t, false, at),
                Arg::Same if m.on & HOLDER != 0 => self.relate(from, inside, t, false, at),
                Arg::Vec => self.relate(from.inner(), elem, elem_t, true, at),
                Arg::Slice if m.takes != Takes::Look => { let from = if by.is_some() { from.inner() } else { from.sub(1, elem.n as usize) }; self.relate(from, elem, elem_t, false, at) }
                _ => {}
            }
            // `Err(x)` has the type of what `ok_or` is given, and `and` gives that itself.
            if m.gives == Gives::Given { return from }
            if m.gives == Gives::OrError {
                let mut all = self.regions_of(inside).to_vec();
                all.extend(self.regions_of(if by.is_some() { from.inner() } else { from }));
                return self.pooled(&all);
            }
        }
        let refer = |f: &mut Self, what: &[Val]| {
            let mut all = vec![];
            for v in what { all.extend(by); all.extend(f.regions_of(*v)) }
            f.pooled(&all)
        };
        match m.gives {
            Gives::Text | Gives::Bytes | Gives::SomeText => refer(self, &[NO]),
            Gives::SomePair => refer(self, &[NO, NO]),
            Gives::Slice | Gives::SomePart | Gives::SomePartMut | Gives::ElemMut => refer(self, &[elem]),
            Gives::Refs => { let parts: Vec<Val> = (0..self.tt.get(t).map_or(0, |d| d.len as u32)).map(|i| self.part_val(t, i, inside)).collect(); refer(self, &parts) }
            Gives::Derefs => refer(self, &[elem]),
            Gives::Elem | Gives::SomeElem => elem,
            Gives::Error | Gives::SomeError => self.part_val(t, 1, inside),
            Gives::Same | Gives::Vec | Gives::SomeSame => inside,
            // Without the reference.
            Gives::Owned => inside.inner(),
            Gives::Unit | Gives::Usize | Gives::Bool | Gives::String | Gives::SomeUsize | Gives::SomeU32 | Gives::SomeChar | Gives::Found | Gives::Parsed | Gives::Flagged | Gives::Given | Gives::OrError => NO,
        }
    }

    // -------------------------------------------- Steps into a value

    /// Step to a field or part.
    pub(super) fn into_part(&mut self, p: &mut Place, i: u32) {
        let t = self.part_type(p.ty, i);
        if self.tt.as_struct(p.ty).is_some_and(|s| s.marked()) && !p.steps.contains(&DEREF) { p.within = Some((p.ty, p.steps.len() as u32)) }
        if self.full {
            let n = if t < STRUCT { 0 } else { self.slots(t) };
            p.val = if n == 0 { NO } else if let Some(d) = self.tt.get(p.ty) {
                let before = self.tt.parts_of(d)[..i as usize].iter().map(|p| self.slots(*p)).sum();
                p.val.sub(before, n)
            } else { self.field_val(p.ty, i, p.val) };
        }
        p.ty = t;
        p.steps.push(i);
    }
    /// The regions of a field of a struct that has the regions `v`.
    pub(super) fn field_val(&mut self, t: Tv, i: u32, v: Val) -> Val {
        // One without lifetimes can have references that last for ever.
        let Some(s) = self.tt.as_struct(t).filter(|_| self.slots(t) == v.n as usize) else { if self.full && !self.dead && v != NO { self.involved((0, 0)) } return NO };
        if s.closure.is_some() {
            let fields: Vec<usize> = self.tt.fields_of(s)[..=i as usize].iter().map(|f| self.slots(f.ty)).collect();
            return v.sub(fields[..i as usize].iter().sum(), fields[i as usize]);
        }
        let (sym, env) = (s.sym, s.args.clone());
        let (named, types) = self.arguments_in(t, v);
        let Some(Sig::Struct(s)) = self.tt.sigs.signature(sym) else { return NO };
        let Some(f) = s.fields.iter().chain(s.variants.iter().flatten().flat_map(|v| &v.fields)).nth(i as usize) else { return NO };
        let mut out = vec![];
        self.annotate(&f.ty, ERR, Names { of: sym, env: &env, named: &named, types: &types, calls: false, own: false, anon: Anon::New, sound: false, at: (0, 0), hidden: None }, &mut out);
        self.pooled(&out)
    }
    /// What the lifetimes and type parameters of a declared type stand for in a value of it.
    pub(super) fn arguments_in(&self, t: Tv, v: Val) -> (Vec<u32>, Vec<Vec<u32>>) {
        let (all, Some(s)) = (self.regions_of(v), self.tt.as_struct(t)) else { return Default::default() };
        let (named, mut rest) = all.split_at((s.lives as usize).min(all.len()));
        let types = s.args.iter().map(|a| { let (this, more) = rest.split_at(self.slots(*a).min(rest.len())); rest = more; this.to_vec() }).collect();
        (named.to_vec(), types)
    }
    /// The regions of a part of a tuple or the like, or of a field.
    pub(super) fn part_val(&mut self, t: Tv, i: u32, v: Val) -> Val {
        let mut p = Place { val: v, ty: t, ..Place::new(NONE, vec![]) };
        self.into_part(&mut p, i);
        p.val
    }
    /// Step to a part of a list that a pattern is for.
    pub(super) fn into_list(&mut self, p: &mut Place, i: u32) {
        p.ty = self.part_type(p.ty, i);
        p.steps.push(i);
    }
    /// Step to an element.
    pub(super) fn into_element(&mut self, p: &mut Place) {
        p.ty = self.tt.get(p.ty).map_or(ERR, |d| self.tt.vars.settle(d.elem));
        p.steps.push(INDEX);
    }
    /// Step to what a reference leads to.
    pub(super) fn into_target(&mut self, p: &mut Place) {
        let shared = self.tt.kind(p.ty) != Some(T::RefMut);
        if !shared && p.via.is_empty() { p.via.extend(self.keeper(p.root)) }
        if let Some(&r) = self.regions_of(p.val).first() {
            // What is behind a `&` lasts as long as that says.
            if shared { p.via.clear() }
            p.via.push(r);
        } else if shared { p.via.clear() }
        p.shared |= shared;
        p.val = p.val.inner();
        p.ty = if p.ty == REF_STR { STR } else { self.behind_type(p.ty) };
        p.steps.push(DEREF);
    }
}
/// Nobody looks at those that are new for each call.
fn nobodys(all: &mut [u32]) { for r in all { if *r == NOBODY { *r = ALWAYS } } }
fn add<T: PartialEq>(list: &mut Vec<T>, x: T) { if !list.contains(&x) { list.push(x) } }
