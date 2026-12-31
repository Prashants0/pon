//! Regions in calls of functions with type parameters: what the bounds say of them, and the
//! types that follow from others.
//!
//! A type parameter stands for a type with regions of its own, the same ones wherever it is
//! mentioned. Where a bound or an `impl` makes types equal, their regions are the same too.
use super::loans::{EACH, NOBODY};
use super::*;
use crate::instance::{self, is_std};
use crate::traits::{Answer, Reason, Trait};
use crate::types::Kind as T;
use crate::written::{ANON, Lt, LINK, Bound, TraitRef};

/// How deeply implementations are followed that need others. What is deeper is refused. More than what `traits` allows,
/// so that this says nothing new.
const MAX_DEPTH: u32 = crate::MAX_LEVELS + 8;

/// The traits, with their regions, that were gone through on the way to others. Several may ask for the same one, and that
/// again and again, so without this the ways would double with each level.
type Seen = Vec<(Trait, Vec<Vec<u32>>)>;

#[derive(PartialEq, Eq, Hash)]
pub(super) struct Bounds {
    sym: SymId, env: Vec<Tv>, named: Vec<u32>, types: Vec<Vec<u32>>, at: (u32, u32),
}

/// What can be called takes and gives values with these regions. From `EACH` on they are
/// lifetimes that are new ones for each call.
pub(super) struct Signature { pub params: Vec<u32>, pub ret: Vec<u32>, types: (Tv, Tv) }

/// Types of the library that only let go what they have when they go away: Rust says `#[may_dangle]` of what is in them.
/// Every other one with an `impl Drop` may look at it.
const LETS_GO: [&str; 9] = ["HashMap", "HashIntoIter", "Box", "Rc", "Weak", "Arc", "ArcWeak", "VecDeque", "BTreeMap"];
/// Those that look at it in Rust, but have no `impl Drop` here.
const LATE: [&str; 11] = ["BTreeSetIntoIter", "Drain", "DrainText", "DequeDrain", "HashDrain", "HashSetDrain", "ArrayIter", "BTreeIntoIter", "BTreeIntoKeys", "BTreeIntoValues", "ScopedJoinHandle"];

/// Does this one of the library itself look at what it has when it goes away?
fn looks(tt: &Types, s: &crate::types::Struct) -> bool {
    if !is_std(s.sym) { return false }
    let name = tt.sigs.name(s.sym);
    LATE.contains(&name) || s.custom & Known::Drop.bit() != 0 && !LETS_GO.contains(&name)
}
fn uses_late(tt: &Types, t: Tv, seen: &mut Vec<Tv>) -> bool {
    let t = tt.vars.settle(t);
    // Of `X::Item<'a>` nobody knows what it does with that `'a` when it goes away.
    if is_param(t) { return (tt.is_opaque(t) || tt.params.get((t - PARAM) as usize).is_some_and(|p| p.of.is_some()) && tt.slots(&tt.vars, t) > 0) && !tt.is_copy(&tt.vars, t) }
    if tt.is_object(t) { return true }
    // It has nothing that could be gone.
    if tt.slots(&tt.vars, t) == 0 { return false }
    if let Some(s) = tt.as_struct(t) { return if s.closure.is_some() { tt.fields_of(s).iter().any(|f| uses_late(tt, f.ty, seen)) } else {
        if s.lives == 0 && s.args.is_empty() || seen.contains(&t) || tt.never_drops(s) { return false }
        if s.marked() { return true }
        seen.push(t);
        let name = if is_std(s.sym) { tt.sigs.name(s.sym) } else { "" };
        // In Rust the one has nothing, and the other only counts that it goes away.
        if matches!(name, "Empty" | "Weak") { return false }
        // Some of the library have only an address of what is theirs: then the type arguments say what that is.
        looks(tt, s) || tt.fields_of(s).iter().any(|f| uses_late(tt, f.ty, seen))
            || !name.is_empty() && s.lives == 0 && s.args.iter().any(|a| uses_late(tt, *a, seen))
    } }
    let Some(d) = tt.get(t).filter(|_| !tt.is_ref(t)) else { return false };
    if d.kind.is_compound() { tt.parts_of(d).iter().any(|p| uses_late(tt, *p, seen)) } else { uses_late(tt, d.elem, seen) }
}

/// A bound that says that something has a trait.
struct Given<'s> {
    /// The regions that it says this for, as `Flow::runs_of` gives them.
    runs: Vec<Vec<u32>>,
    by: &'s TraitRef,
    /// What names mean in it.
    n: Scope,
    each: Vec<(Lt, u32)>,
}
impl Given<'_> {
    /// The regions, but those that the bound declares itself by their order.
    fn shape(&self) -> Vec<Vec<u32>> {
        let mut own = vec![];
        self.runs.iter().map(|run| run.iter().map(|r| if !self.each.iter().any(|e| e.1 == *r) { *r } else {
            EACH + own.iter().position(|o| o == r).unwrap_or_else(|| { own.push(*r); own.len() - 1 }) as u32
        }).collect()).collect()
    }
}
/// `Self::Name` in the trait `by`, which has it.
pub(super) fn own_type(tt: &Types, by: SymId, name: &str) -> Type {
    let of = if tt.sigs.defaults > 0 && crate::families::is_family(tt.sigs.name(by)) { tt.trait_sig(by).map(|t| crate::families::itself(tt.sigs.name(by), &t.around.gen_)) } else { None };
    Type::Assoc(Box::new((Type::Param(0), of, name.into())))
}
/// A trait that another one asks for: its regions, what asks for it if that says more, and what `for<'a>` declares on the way.
type Climbed<'s> = (Vec<Vec<u32>>, Option<(&'s TraitRef, Scope)>, Vec<(Lt, u32)>);
/// What names mean where a bound stands, as in `Names`.
#[derive(Clone)]
pub(super) struct Scope { pub of: SymId, pub env: Vec<Tv>, pub named: Vec<u32>, pub types: Vec<Vec<u32>>, pub anon: Anon, pub hidden: Option<Vec<u32>> }
impl Scope {
    pub(super) fn names(&self, at: (u32, u32)) -> Names<'_> { Names { of: self.of, env: &self.env, named: &self.named, types: &self.types, calls: false, own: false, anon: self.anon, sound: false, at, hidden: self.hidden.as_deref() } }
}

impl<'s> Flow<'_, '_, 's> {
    /// Which lifetimes last longer than others, by the header of a declaration.
    pub(super) fn outlive(&mut self, g: Option<&Generics>, n: Names) {
        let Some(g) = g else { return };
        for o in &g.outlives { self.longer(o, n) }
        for l in g.lasting.iter().filter(|l| !matches!(l.0, Type::Opaque(_))) { self.lasts_as_long(l, n) }
    }
    /// The same where the header may be relied on.
    pub(super) fn relies(&mut self, g: Option<&Generics>, n: Names) {
        let Some(g) = g else { return };
        for o in &g.outlives { self.longer(o, n) }
        for l in g.lasting.iter().filter(|l| !matches!(l.0, Type::Opaque(_))) { self.relies_on(l, n) }
    }
    /// Each part of the type lasts that long. Of an associated type that says nothing of what it follows from, and what it leads to
    /// is not looked into: from `<S as Tr>::A: 'static` nothing follows for the `'a` in it.
    pub(super) fn relies_on(&mut self, (t, l): &(Type, Lt), n: Names) {
        let (mut lives, mut types) = (vec![], vec![]);
        instance::components(self.tt.sigs, is_std(n.of), t, &mut lives, &mut types);
        for a in lives.into_iter().filter(|a| *a != ANON) { self.longer(&(a, *l), n) }
        for t in types {
            if let Type::Param(_) = t { self.lasts_as_long(&(t, *l), n); continue }
            let (this, l) = (self.in_place(&t, n), self.life(*l, n.named));
            if is_param(this) && let Some(r) = self.rigid_run(this).first() { self.l.flow(*r, l, n.at) }
        }
    }
    /// `'a: 'b`.
    pub(super) fn longer(&mut self, (a, b): &(Lt, Lt), n: Names) {
        let [a, b] = [*a, *b].map(|l| self.life(l, n.named));
        // Of one that is new for each call, that is taken for granted.
        if a < EACH && b < EACH { self.l.flow(a, b, n.at) }
    }
    /// `T: 'a`.
    pub(super) fn lasts_as_long(&mut self, (t, l): &(Type, Lt), n: Names) {
        let (mut run, l) = (vec![], self.life(*l, n.named));
        // As in `longer`.
        if l >= EACH && l != NOBODY { return }
        self.annotate(t, ERR, Names { sound: false, ..n }, &mut run);
        if !run.is_empty() { let t = if let Type::Param(i) = t { n.env.get(*i as usize).copied().unwrap_or(ERR) } else { self.in_place(t, n) }; run = self.kept_in(t, &run) }
        if !run.contains(&NOBODY) { for r in run { self.l.flow(r, l, n.at) } }
    }
    /// What must last as long as a type does, of its regions: all but what a closure or function takes and gives.
    pub(super) fn kept_in(&mut self, t: Tv, run: &[u32]) -> Vec<u32> {
        let mut out = vec![];
        // Where the type is not known, all of it counts.
        if self.slots(t) != run.len() { out = run.to_vec() } else {
            let outer = std::mem::replace(&mut self.only_kept, true);
            self.each_slot(t, &mut 0, Way::Along, &mut |_, i, _| out.extend(run.get(i)));
            self.only_kept = outer;
        }
        out.retain(|r| !self.l.is_quiet(*r));
        out
    }
    /// What the traits in the header say of how long something lasts, as `trait A: 'static` and `type B: 'static` do.
    pub(super) fn promised(&mut self, bounds: &'s [Bound]) {
        for (list, n) in std::iter::once((bounds, self.scope_here())).chain(self.promises.clone()) { for b in list { self.promised_by(&b.ty, &b.of, &n) } }
        for i in 0..self.rigid.len() {
            let Some((by, own)) = self.tt.params[i].of.clone().filter(|_| !self.tt.is_opaque(PARAM + i as u32)) else { continue };
            // It lasts as long as all that it follows from.
            if by.args.iter().all(|a| self.slots(*a) == 0 || self.tt.same(*a, by.args[0])) && self.lives_of(by.of) == 0 && let &[r] = &self.rigid_run(by.args[0])[..] { self.l.flow(self.rigid[i], r, (0, 0)) }
            let Some(a) = self.tt.trait_sig(by.of).filter(|_| !is_std(by.of)).and_then(|s| s.assoc.iter().find(|a| *a.name == *own)) else { continue };
            if a.lives.is_empty() && a.bounds.is_empty() { continue }
            let run = self.rigid_run(by.args[0]);
            for mut runs in self.given(&by, &run, 0).into_iter().map(|g| g.runs) {
                let named = runs.split_off(by.args.len()).concat();
                for l in &a.lives { let l = self.life(*l, &named); self.l.flow(self.rigid[i], l, (0, 0)) }
                let n = Scope { of: by.of, env: by.args.clone(), named, types: runs, anon: Anon::New, hidden: None };
                let ty = own_type(self.tt, by.of, &own);
                for b in &a.bounds { self.promised_by(&ty, b, &n) }
            }
        }
    }
    /// What names mean in the header of this declaration.
    fn scope_here(&mut self) -> Scope {
        let env = self.tt.frame.env.clone();
        let types = env.iter().map(|t| if is_param(*t) { self.rigid_run(*t) } else { vec![] }).collect();
        Scope { of: self.sym, env, named: self.lives.clone(), types, anon: Anon::New, hidden: None }
    }
    /// The bounds that can be relied on here, and what names mean in them.
    fn relied_on(&mut self) -> Vec<(&'s [Bound], Scope)> { std::iter::once((self.tt.frame.bounds, self.scope_here())).chain(self.promises.clone()).collect() }
    fn promised_by(&mut self, ty: &Type, by: &'s TraitRef, n: &Scope) {
        // Of those of the library, only `Any` says something of this.
        if self.tt.look_trait(&by.name, is_std(n.of)).is_none_or(|of| is_std(of) && self.tt.sigs.name(of) != "Any") { return }
        let found = self.tt.inside(n.of, n.env.clone(), |tt| { let this = tt.resolve_unsized(ty).ok()?; tt.trait_ref(this, by).ok() });
        let Some((is, _)) = found else { return };
        let outer = self.declared_here.replace((false, vec![]));
        let mut run = vec![];
        if matches!(ty, Type::Assoc(_)) { run = self.rigid_run(is.args[0]) } else { self.annotate(ty, is.args[0], n.names((0, 0)), &mut run) }
        let runs = self.runs_of(run, Some(by), &is, n.names((0, 0)));
        self.lasts_by(&is, runs, 0, &mut vec![]);
        self.declared_here = outer;
    }
    /// Was the trait gone through before, with these regions? If not, it is now. The first cannot come again.
    fn again(&self, is: &Trait, runs: &[Vec<u32>], depth: u32, seen: &mut Seen) -> bool {
        if depth == 0 { return false }
        if seen.iter().any(|(s, r)| s.of == is.of && r == runs && s.args.iter().zip(&is.args).all(|(a, b)| self.tt.same(*a, *b))) { return true }
        seen.push((is.clone(), runs.to_vec()));
        false
    }
    fn lasts_by(&mut self, is: &Trait, mut runs: Vec<Vec<u32>>, depth: u32, seen: &mut Seen) {
        let Some(sig) = self.tt.trait_sig(is.of).filter(|_| depth < MAX_DEPTH) else { return };
        if !sig.supers.is_empty() && self.again(is, &runs, depth, seen) { return }
        let named = runs.split_off(is.args.len()).concat();
        // One that stands for a type with lifetimes of its own is there only where the `where` of that holds.
        let family = crate::families::is_family(self.tt.sigs.name(is.of));
        for (_, l) in sig.around.gen_.lasting.iter().filter(|l| l.0 == Type::Param(0) && !family) {
            let l = self.life(*l, &named);
            // Longer than any other is for ever.
            let l = if self.declared_here.iter().any(|d| d.1.iter().any(|k| k.1 == l)) { ALWAYS } else { l };
            for r in &runs[0] { self.l.flow(*r, l, (0, 0)) }
        }
        let n = Names { of: is.of, env: &is.args, named: &named, types: &runs, calls: false, own: false, anon: Anon::New, sound: false, at: (0, 0), hidden: None };
        for s in &sig.supers {
            let Ok((up, _)) = self.tt.inside(is.of, is.args.clone(), |tt| tt.trait_ref(is.args[0], s)) else { continue };
            let next = self.runs_of(runs[0].clone(), Some(s), &up, n);
            self.lasts_by(&up, next, depth + 1, seen);
        }
    }
    /// What the bounds of a function say of the types that it is called with.
    pub(super) fn call_bounds(&mut self, sym: SymId, g: Option<&Generics>, n: Names) {
        if let Some((is, _)) = self.tt.trait_of(sym, n.env) && instance::calls(is.of).is_none() {
            let mut runs = n.types[..is.args.len()].to_vec();
            runs.push(n.named[..self.lives_of(is.of).min(n.named.len())].to_vec());
            self.proven(&is, &runs, n.at, 0);
        }
        for b in g.iter().flat_map(|g| &g.bounds) { self.bound(b, n, 0) }
    }
    /// What the result of this function hides does what the header says. `n`: what names mean there.
    pub(super) fn hide(&mut self, g: &Generics, n: Names) {
        for (t, l) in &g.lasting {
            let Type::Opaque(k) = t else { continue };
            let l = self.named(*l, n);
            let run = self.hides[*k as usize].clone();
            // With `use<'a>` it has no other one, not even one that lasts longer.
            if g.exact.checked_shr(*k as u32).unwrap_or(0) & 1 != 0 { for r in run { if !self.l.is_quiet(r) { self.l.flow(r, l, n.at); self.l.flow(l, r, n.at) } } continue }
            for r in self.kept_in(self.tt.hiding[*k as usize], &run) { self.l.flow(r, l, n.at) }
        }
        for (t, run) in self.tt.hiding.clone().into_iter().zip(self.hides.clone()) { self.well_formed(t, &run, n.at) }
        for (k, list) in g.opaque.iter().enumerate() { for of in list { self.holds(&Type::Opaque(k as u8), of, Names { sound: false, ..n }, 0) } }
    }
    /// May something use what is in a value of this type when it goes away?
    pub(super) fn ends_late(&mut self, t: Tv) -> bool { self.tt.sure(t, |tt| uses_late(tt, t, &mut vec![])) }
    /// The regions in a value of this type that something in it may use when it goes away: those of a type with a
    /// `drop`, but not those of what is only beside it.
    pub(super) fn looked_at(&mut self, t: Tv, v: Val, seen: &mut Vec<(Tv, Vec<u32>)>, out: &mut Vec<u32>) {
        let t = self.tt.vars.settle(t);
        let run = self.regions_of(v).to_vec();
        if run.is_empty() || !self.ends_late(t) { return }
        // The same type again with the same lifetimes adds nothing.
        if seen.iter().any(|s| s.0 == t && s.1 == run) { return }
        let all = |out: &mut Vec<u32>| for r in &run { if !out.contains(r) { out.push(*r) } };
        if is_param(t) || self.tt.is_object(t) || seen.len() > 50 { return all(out) }
        let parts: Vec<Tv> = if let Some(s) = self.tt.as_struct(t) {
            if s.marked() || looks(self.tt, s) { return all(out) }
            if s.closure.is_none() && is_std(s.sym) && s.lives == 0 {
                let args = s.args.clone();
                let (_, types) = self.arguments_in(t, v);
                for (a, run) in args.iter().zip(&types) { let v = self.pooled(run); self.looked_at(*a, v, seen, out) }
            }
            let Some(s) = self.tt.as_struct(t) else { return };
            self.tt.fields_of(s).iter().map(|f| f.ty).collect()
        } else if let Some(d) = self.tt.get(t).filter(|_| !self.tt.is_ref(t)) {
            if !d.kind.is_compound() { return self.looked_at(d.elem, v, seen, out) }
            self.tt.parts_of(d).to_vec()
        } else { return };
        seen.push((t, run));
        for (i, p) in parts.iter().enumerate() {
            if self.ends_late(*p) { let v = self.part_val(t, i as u32, v); self.looked_at(*p, v, seen, out) }
        }
    }
    /// The regions `run` of a type have what its type parameters stand for, also where no value says so.
    pub(super) fn tie(&mut self, t: Tv, run: &[u32], at: (u32, u32)) {
        if run.is_empty() || self.rigid.is_empty() { return }
        let t = self.tt.vars.settle(t);
        if is_param(t) { if !self.tt.is_opaque(t) && let Some(r) = self.rigid.get((t - PARAM) as usize) { self.l.flow(*r, run[0], at) } return }
        let (parts, from): (Vec<Tv>, usize) = if let Some(s) = self.tt.as_struct(t) {
            if s.closure.is_some() { return }
            (s.args.clone(), s.lives as usize)
        } else if let Some(d) = self.tt.get(t) {
            if d.kind.is_compound() { (self.tt.parts_of(d).to_vec(), 0) } else { (vec![d.elem], self.tt.is_ref(t) as usize) }
        } else { return };
        let runs = self.split(&parts, run.get(from..).unwrap_or(&[]));
        for (p, run) in parts.iter().zip(&runs) { self.tie(*p, run, at) }
    }
    /// What a type demands of the lifetimes in it, which are `run`.
    fn well_formed(&mut self, t: Tv, run: &[u32], at: (u32, u32)) {
        let t = self.tt.vars.settle(t);
        if run.is_empty() { return }
        let parts = if let Some(s) = self.tt.as_struct(t) {
            if s.object {
                // What it is about, after its lifetimes.
                if s.closure.is_some() { return }
                let args = s.args.clone();
                let runs = self.split(&args, &run[s.lives as usize..]);
                return for (a, run) in args.iter().zip(&runs) { self.well_formed(*a, run, at) };
            }
            if s.closure.is_some() { self.tt.fields_of(s).iter().map(|f| f.ty).collect() } else {
                let (sym, args, v) = (s.sym, s.args.clone(), self.pooled(run));
                let (named, types) = self.arguments_in(t, v);
                self.lasting(sym, &named, &types, |_| args.clone(), at);
                return for (a, run) in args.iter().zip(&types) { self.well_formed(*a, run, at) };
            }
        } else if let Some(d) = self.tt.get(t) {
            if !d.kind.is_compound() {
                let inner = &run[self.tt.is_ref(t) as usize..];
                if inner.len() < run.len() { for r in inner.iter().filter(|r| !self.l.is_quiet(**r)).copied().collect::<Vec<_>>() { self.l.flow(r, run[0], at) } }
                return self.well_formed(d.elem, inner, at);
            }
            self.tt.parts_of(d).to_vec()
        } else { return };
        let mut rest = run;
        for p in parts { let (this, more) = rest.split_at(self.slots(p).min(rest.len())); rest = more; self.well_formed(p, this, at) }
    }
    /// The regions of the types `a` and `b`, which are the same type.
    #[track_caller]
    pub(super) fn equate(&mut self, a: &[u32], b: &[u32], at: (u32, u32)) {
        if a.len() != b.len() { return self.unknown(at) }
        for (&a, &b) in a.iter().zip(b) {
            // What a header asks for does not follow from its being there.
            if self.l.is_open() && self.l.is_outer(a) && self.l.is_outer(b) { if a != b { self.early.push((a, b)) } continue }
            self.l.flow(a, b, at);
            self.l.flow(b, a, at)
        }
    }
    /// Nothing that Rust has should lead here, and nothing may be taken for granted.
    #[cold]
    #[cfg_attr(debug_assertions, track_caller)]
    pub(super) fn unknown(&mut self, at: (u32, u32)) {
        if !self.p.diags.is_empty() || self.tt.blocked { return }
        debug_assert!(false, "regions do not fit");
        self.involved(at)
    }
    /// The same where a program with other errors, which are found later, may lead.
    #[cold]
    pub(super) fn involved(&mut self, at: (u32, u32)) {
        if !self.p.diags.is_empty() || self.tt.blocked { return }
        self.diags.push(diag("unsupported", at.0, at.1, "the lifetimes in these types are too involved".into()));
    }
    /// Something is wrong here that is reported elsewhere. Should nobody do so, this place is named.
    #[cold]
    pub(super) fn told_elsewhere(&mut self, at: (u32, u32)) {
        self.tt.blocked = true;
        self.tt.sigs.leave(self.sym, at);
    }
    pub(super) fn in_place(&mut self, t: &Type, n: Names) -> Tv {
        self.tt.inside(n.of, n.env.to_vec(), |tt| tt.resolve_unsized(t)).unwrap_or_else(|_| {
            // That is reported where the type stands.
            self.told_elsewhere(n.at);
            ERR
        })
    }
    pub(super) fn new_run(&mut self, t: Tv) -> Vec<u32> {
        let run: Vec<u32> = (0..self.slots(t)).map(|_| self.l.region(NONE)).collect();
        if self.tt.hides { self.hush(t, &run) }
        run
    }

    /// The bound `b` holds, where names mean what `n` says.
    pub(super) fn bound(&mut self, b: &Bound, n: Names, depth: u32) {
        self.holds(&b.ty, &b.of, Names { sound: false, anon: Anon::New, ..n }, depth);
    }
    pub(super) fn holds(&mut self, ty: &Type, by: &TraitRef, n: Names, depth: u32) {
        let outer = self.declared_here.replace((true, vec![]));
        self.holds_here(ty, by, n, depth);
        self.declared_here = outer;
    }
    fn holds_here(&mut self, ty: &Type, by: &TraitRef, n: Names, depth: u32) {
        let this = self.in_place(ty, n);
        let mut run = vec![];
        self.annotate(ty, this, n, &mut run);
        let Ok((is, assoc)) = self.tt.inside(n.of, n.env.to_vec(), |tt| tt.trait_ref(this, by)) else {
            // That is reported where the bound stands.
            self.told_elsewhere(n.at);
            return;
        };
        if instance::calls(is.of).is_some() { return self.fits_call(this, &run, by, n) }
        let runs = self.runs_of(run, Some(by), &is, n);
        if assoc.is_empty() {
            if runs.iter().any(|r| !r.is_empty()) { self.proven(&is, &runs, n.at, depth); }
            return;
        }
        for ((name, _), (_, written)) in assoc.iter().zip(&by.assoc) {
            let Some(of) = self.tt.declares(&is, name) else {
                // This too is reported where the bound stands.
                self.told_elsewhere(n.at);
                return;
            };
            let mut all = vec![];
            self.climb(&is, runs.clone(), None, &of, &mut all, &[], 0, &mut vec![]);
            let Some((runs, _, each)) = all.pop() else { return self.unknown(n.at) };
            if !each.is_empty() { return self.involved(n.at) }
            let (t, found) = self.projected(of, &runs, name, n.at, depth);
            // If it is of another type, that is reported at the `impl`.
            let other = self.in_place(written, n);
            if self.slots(other) != self.slots(t) { return self.told_elsewhere(n.at) }
            let mut want = vec![];
            self.annotate(written, t, n, &mut want);
            self.equate(&found, &want, n.at);
        }
    }
    /// The regions of the arguments of a trait, and at the end those of its lifetimes. The first is `this`, and the others are written in `of`.
    pub(super) fn runs_of(&mut self, this: Vec<u32>, of: Option<&TraitRef>, is: &Trait, n: Names) -> Vec<Vec<u32>> {
        let mut runs = vec![this];
        for i in 1..is.args.len() {
            let mut run = vec![];
            match of {
                Some(of) if i <= of.args.len() => self.annotate(&of.args[i - 1], is.args[i], n, &mut run),
                // What is not written there is the type itself.
                Some(_) => run = runs[0].clone(),
                None => run = self.new_run(is.args[i]),
            }
            runs.push(run);
        }
        let lives = (0..self.lives_of(is.of)).map(|i| match of { Some(of) => self.named(of.lives.get(i).copied().unwrap_or(ANON), n), None => self.l.region(NONE) }).collect();
        runs.push(lives);
        runs
    }
    /// How many lifetimes a trait has as parameters.
    pub(super) fn lives_of(&self, of: SymId) -> usize { self.tt.trait_sig(of).map_or(0, |s| s.around.gen_.lives.len()) }
    /// If something has the trait `is` with the regions `runs`, those of `to`, which is that or one that it asks for.
    /// `by`: the bound that says so, if it is not the first one.
    #[allow(clippy::type_complexity)]
    fn climb(&mut self, is: &Trait, runs: Vec<Vec<u32>>, by: Option<(&'s TraitRef, Scope)>, to: &Trait, out: &mut Vec<Climbed<'s>>, each: &[(Lt, u32)], depth: u32, seen: &mut Seen) {
        if is.of == to.of && is.args.iter().zip(&to.args).all(|(a, b)| self.tt.same(*a, *b)) {
            let by = by.filter(|b| !b.0.assoc.is_empty());
            if by.is_some() || !out.iter().any(|o| o.0 == runs) { out.push((runs, by, each.to_vec())) }
            return;
        }
        let Some(sig) = self.tt.trait_sig(is.of).filter(|s| depth < MAX_DEPTH && !s.supers.is_empty()) else { return };
        if self.again(is, &runs, depth, seen) { return }
        for s in &sig.supers {
            let Ok((up, _)) = self.tt.inside(is.of, is.args.clone(), |tt| tt.trait_ref(is.args[0], s)) else { continue };
            let (types, lives) = runs.split_at(is.args.len());
            let n = Names { of: is.of, env: &is.args, named: lives.first().map_or(&[], |l| l), types, calls: false, own: false, anon: Anon::New, sound: false, at: (0, 0), hidden: None };
            // What `for<'a>` declares there is another lifetime for each use.
            let outer = self.declared_here.replace((false, vec![]));
            let next = self.runs_of(runs[0].clone(), Some(s), &up, n);
            let mut own = std::mem::replace(&mut self.declared_here, outer).map_or(vec![], |d| d.1);
            own.extend_from_slice(each);
            let by = Scope { of: is.of, env: is.args.clone(), named: lives.first().cloned().unwrap_or_default(), types: types.to_vec(), anon: Anon::New, hidden: None };
            self.climb(&up, next, Some((s, by)), to, out, &own, depth + 1, seen);
        }
    }
    /// Is the trait `to` this one, or one that it asks for?
    fn leads(&mut self, is: &Trait, to: &Trait) -> bool {
        let same = |f: &Self, a: &Trait, b: &Trait| a.of == b.of && a.args.iter().zip(&b.args).all(|(a, b)| f.tt.same(*a, *b));
        if same(self, is, to) { return true }
        let mut all = self.tt.supers(is);
        let mut next = 0;
        while let Some(s) = all.get(next).cloned() {
            if same(self, &s, to) { return true }
            next += 1;
            for more in self.tt.supers(&s) { if !all.iter().any(|a| same(self, a, &more)) { all.push(more) } }
        }
        false
    }
    /// What a function was called with, if `t` is what its result hides, as the regions of that say it: which of
    /// those that it hides, and what names mean in its header.
    fn opened(&mut self, t: Tv, run: &[u32]) -> Option<(u8, Scope)> {
        let (of, env, k) = self.tt.params.get(t.wrapping_sub(PARAM) as usize)?.hidden.clone()?;
        let Some(Sig::Fn(f)) = self.tt.sigs.signature(of) else { return None };
        let lives = f.generics.as_ref().map_or(0, |g| g.lives.len());
        let count = run.len().checked_sub(lives + env.iter().map(|t| self.slots(*t)).sum::<usize>())?;
        let (hidden, rest) = run.split_at(count);
        let (named, rest) = rest.split_at(lives);
        let types = self.split(&env, rest);
        let result = self.tt.inside(of, env.clone(), |tt| tt.elided(f).ok().map(|(i, l)| (tt.left_out(&f.params[..i]), l)));
        let result = match result { Some((i, ANON)) => hidden.get(i).copied(), Some((_, l)) => Some(self.life(l, named)), None => None };
        Some((k, Scope { of, env, named: named.to_vec(), types, anon: Anon::Is(result.unwrap_or(ALWAYS)), hidden: Some(hidden.to_vec()) }))
    }
    /// The regions of these types, one after another.
    fn split(&self, types: &[Tv], mut run: &[u32]) -> Vec<Vec<u32>> {
        types.iter().map(|t| { let (this, rest) = run.split_at(self.slots(*t).min(run.len())); run = rest; this.to_vec() }).collect()
    }
    /// Those of a parameter of this function, or of what follows from one.
    pub(super) fn rigid_run(&mut self, t: Tv) -> Vec<u32> {
        let t = self.tt.vars.settle(t);
        let mut run = self.new_run(t);
        if is_param(t) && let Some(to) = run.first_mut() {
            if let Some(r) = self.rigid.get((t - PARAM) as usize) { *to = *r } else if !self.tt.is_opaque(t) { self.involved((0, 0)) }
        }
        run
    }
    /// The regions of the arguments of the trait `by`, and at the end those of its lifetimes, if those of an associated type
    /// in it are `run`.
    fn around(&mut self, by: &Trait, run: &[u32]) -> Vec<Vec<u32>> {
        let mut all = if self.tt.follows_whole(by.args[0]) { self.split(&by.args, run) } else {
            let mut all = vec![self.rigid_run(by.args[0])];
            all.extend(self.split(&by.args[1..], run.get(1..).unwrap_or(&[])));
            all
        };
        all.push(run[run.len() - self.lives_of(by.of).min(run.len())..].to_vec());
        all
    }
    /// The bounds that say that something has a trait, with the regions that they say it for. `run`: those of what has it.
    fn given(&mut self, is: &Trait, run: &[u32], depth: u32) -> Vec<Given<'s>> {
        let mut all: Vec<Given> = vec![];
        let this = self.tt.vars.settle(is.args[0]);
        if let Some((k, n)) = self.opened(this, run) {
            let list = self.tt.generics_of(n.of).and_then(|g| g.opaque.get(k as usize));
            for b in list.into_iter().flatten() { self.given_by(&Type::Opaque(k), b, is, &n, &mut all) }
            return all;
        }
        for (list, n) in self.relied_on() { for b in list { self.given_by(&b.ty, &b.of, is, &n, &mut all) } }
        // Or the trait that has the type as an associated one does.
        if is_param(this) && let Some((by, own)) = self.tt.params[(this - PARAM) as usize].of.clone() && let Some(sig) = self.tt.trait_sig(by.of) && depth < MAX_DEPTH {
            let ty = own_type(self.tt, by.of, &own);
            let own_runs = self.around(&by, run);
            let mut around: Vec<Vec<Vec<u32>>> = if self.tt.is_opaque(this) { vec![] } else { self.given(&by, &own_runs[0], depth + 1).into_iter().map(|g| g.runs).collect() };
            if around.is_empty() { around.push(own_runs) }
            for mut runs in around {
                let named = runs.split_off(by.args.len()).concat();
                let n = Scope { of: by.of, env: by.args.clone(), named, types: runs, anon: Anon::New, hidden: None };
                for b in sig.assoc.iter().filter(|a| *a.name == *own).flat_map(|a| &a.bounds) { self.given_by(&ty, b, is, &n, &mut all) }
            }
        }
        all
    }
    /// The same for the bound `ty: by`, where names mean what `n` says.
    fn given_by(&mut self, ty: &Type, by: &'s TraitRef, is: &Trait, n: &Scope, all: &mut Vec<Given<'s>>) {
        let found = self.tt.inside(n.of, n.env.clone(), |tt| { let this = tt.resolve_unsized(ty).ok()?; tt.trait_ref(this, by).ok() });
        let Some((has, _)) = found.filter(|f| instance::calls(f.0.of).is_none() && self.leads(&f.0, is)) else { return };
        let outer = self.declared_here.replace((false, vec![]));
        let mut run = vec![];
        if let Type::Assoc(a) = ty {
            // `annotate` would ask the same again.
            let t = self.tt.vars.settle(has.args[0]);
            let of = if is_param(t) { self.tt.params[(t - PARAM) as usize].of.clone() } else { None };
            let whole = self.tt.is_opaque(t);
            run = if !whole { self.rigid_run(t) } else if let Some((by, _)) = of.as_ref().filter(|o| o.0.of != n.of) {
                // As in `where <&'a C as IntoIterator>::Item: Debug`.
                let mut this = vec![];
                self.annotate(&a.0, by.args[0], n.names((0, 0)), &mut this);
                match &a.1 { Some(written) => self.runs_of(this, Some(written), by, n.names((0, 0))).concat(), None => this }
            } else { let mut all = n.types.concat(); all.extend(&n.named); all };
            if whole { if run.len() != self.slots(t) { self.involved((0, 0)) } } else if let (Some((of, _)), Some(written), true) = (of, &a.1, run.len() > 1) {
                let runs = self.runs_of(vec![], Some(written), &of, n.names((0, 0)));
                run.splice(1.., runs[1..].concat());
            } else if run.len() > 1 && a.0 == Type::Param(0) && a.1.is_none() && run.len() == 1 + n.types[1..].concat().len() + n.named.len() { run.splice(1.., n.types[1..].iter().flatten().chain(&n.named).copied()); }
        } else { self.annotate(ty, has.args[0], n.names((0, 0)), &mut run) }
        let runs = self.runs_of(run, Some(by), &has, n.names((0, 0)));
        let each = std::mem::replace(&mut self.declared_here, outer).map_or(vec![], |d| d.1);
        let mut found = vec![];
        self.climb(&has, runs, None, is, &mut found, &each, 0, &mut vec![]);
        for (runs, up, each) in found {
            if let Some((by, n)) = up { all.push(Given { runs: runs.clone(), by, n, each: each.clone() }) }
            all.push(Given { runs, by, n: n.clone(), each })
        }
    }
    /// A bound says that something has this trait: use it for these regions.
    fn by_bound(&mut self, is: &Trait, runs: &[Vec<u32>], at: (u32, u32)) -> Vec<Given<'s>> {
        let mut all = self.given(is, &runs[0], 0);
        // One that says it for every lifetime says it for these.
        if all.len() > 1 && let Some(i) = all.iter().position(|g| !g.each.is_empty() && g.runs.iter().zip(runs).all(|(a, b)| a.iter().zip(b).all(|(a, b)| a == b || g.each.iter().any(|e| e.1 == *a)))) { all = vec![all.swap_remove(i)] }
        let Some(first) = all.first() else {
            if self.lives_of(is.of) > 0 || runs[1..].iter().any(|r| !r.is_empty()) { self.involved(at) }
            return all;
        };
        if all.iter().any(|g| g.shape() != first.shape()) { self.involved(at); return all }
        for (a, b) in first.runs.iter().zip(runs) {
            // For a lifetime that is new for each call it must say it for every one.
            let is_new = |r: u32| r >= EACH && r != NOBODY;
            if !b.iter().any(|r| is_new(*r)) || a.len() != b.len() { self.equate(a, b, at); continue }
            for (a, b) in a.iter().zip(b) {
                if !is_new(*b) { self.equate(&[*a], &[*b], at) } else if a != b && !first.each.iter().any(|e| e.1 == *a) { self.involved(at); return all }
            }
        }
        all
    }

    /// The regions of `T::Name` or `<T as Trait>::Name`.
    pub(super) fn projection(&mut self, a: &(Type, Option<TraitRef>, Box<str>), n: Names) -> Vec<u32> {
        let n = Names { sound: false, ..n };
        let base = self.in_place(&a.0, n);
        let mut run = vec![];
        self.annotate(&a.0, base, n, &mut run);
        let Ok((is, by)) = self.tt.inside(n.of, n.env.to_vec(), |tt| tt.meant(base, &a.0, a.1.as_ref(), &a.2)) else { self.told_elsewhere(n.at); return vec![] };
        if instance::calls(is.of).is_some() { return self.signature_of(base, &run).map_or(vec![], |s| s.ret) }
        let Some(runs) = self.meant_runs(a, run, &is, by, n) else { self.involved(n.at); return vec![] };
        self.projected(is, &runs, &a.2, n.at, 0).1
    }
    /// The regions of the arguments of `is`, of which `a` is an associated type, as `runs_of` gives them. `run`: those of what has it.
    /// `by`: the trait that is written or that a bound says, which is `is` or asks for it. None if nothing says them all.
    fn meant_runs(&mut self, a: &(Type, Option<TraitRef>, Box<str>), run: Vec<u32>, is: &Trait, by: Option<TraitRef>, n: Names) -> Option<Vec<Vec<u32>>> {
        if is.args.len() == 1 && self.lives_of(is.of) == 0 { return Some(vec![run, vec![]]) }
        let around = self.tt.generics_of(n.of).and_then(|g| g.around.as_ref()).filter(|r| a.1.is_none() && r.this == a.0);
        let mut from = None;
        // In a trait, `Self` has it for the very arguments that are known there, and in an `impl` for those in its header.
        if around.is_some() && a.0 == Type::Param(0) && let Some((root, _)) = self.tt.trait_of(n.of, n.env) && n.types.len() >= root.args.len() {
            let mut runs = n.types[..root.args.len()].to_vec();
            runs.push(n.named.get(..self.lives_of(root.of))?.to_vec());
            from = Some((root, runs));
        } else if let Some(by) = by.or_else(|| around?.of.clone()) && (a.1.is_some() || !by.lives.contains(&ANON) && !by.parts().any(|t| t.lifetimes().contains(&ANON))) {
            let (root, _) = self.tt.inside(n.of, n.env.to_vec(), |tt| tt.trait_ref(is.args[0], &by)).ok()?;
            let runs = self.runs_of(run.clone(), Some(&by), &root, n);
            from = Some((root, runs));
        }
        let mut all = vec![];
        if let Some((root, runs)) = from { self.climb(&root, runs, None, is, &mut all, &[], 0, &mut vec![]) }
        // A trait that this one has `for<'a>` gives another type for each lifetime, and nothing says which one is meant.
        if all.iter().any(|a| !a.2.is_empty()) { return None }
        // Or a bound says it.
        if all.is_empty() {
            let mut all = self.given(is, &run, 0);
            if all.iter().any(|g| g.shape()[1..] != all[0].shape()[1..]) { return None }
            if all.first().is_some_and(|g| g.runs[1..].iter().flatten().any(|r| g.each.iter().any(|e| e.1 == *r))) { return None }
            all.truncate(1);
            return Some(std::iter::once(run).chain(all.pop()?.runs.into_iter().skip(1)).collect());
        }
        all.iter().all(|a| a.0[1..] == all[0].0[1..]).then(|| std::iter::once(run).chain(all[0].0[1..].iter().cloned()).collect())
    }
    /// The type that a trait says is called `name`, and its regions, if those of the trait's arguments are `runs`.
    fn projected(&mut self, is: Trait, runs: &[Vec<u32>], name: &str, at: (u32, u32), depth: u32) -> (Tv, Vec<u32>) {
        let Ok(t) = self.tt.project(is.clone(), name) else {
            // What is wrong with an `impl` is reported there, also that the type lacks another trait which that one asks for.
            self.tt.blocked |= match self.tt.ask(&is, 0) { Answer::Yes(Reason::Impl(sym, _)) => !self.tt.sigs.fits(sym), Answer::No => true, _ => false };
            self.unknown(at);
            return (ERR, vec![]);
        };
        let t = self.tt.vars.settle(t);
        // A `dyn` says it itself, after its lifetimes and the arguments.
        if let Some(lives) = self.tt.as_struct(self.tt.vars.settle(is.args[0])).filter(|s| s.object).map(|s| s.lives as usize) {
            self.object_arguments(&is, runs, at);
            let names = self.tt.object_names(&is);
            let before = is.args[1..].iter().copied().chain(names.iter().take_while(|n| &***n != name).filter_map(|n| self.tt.object_assoc(&is, n)));
            let from = lives + before.map(|t| self.slots(t)).sum::<usize>();
            return (t, runs[0].get(from..from + self.slots(t)).unwrap_or(&[]).to_vec());
        }
        // In a long chain of iterators each one asks for what all those before it give.
        let key = (runs[0].len() >= 8).then(|| (Bounds { sym: is.of, env: is.args.iter().map(|t| self.tt.vars.settle(*t)).collect(), named: vec![], types: runs.to_vec(), at }, Box::from(name)));
        if let Some(run) = key.as_ref().and_then(|k| self.projections.get(k)) { return (t, run.clone()) }
        if let Some((sym, env, named, types)) = self.proven(&is, runs, at, depth) {
            let Some((_, written)) = self.tt.impl_sig(sym).and_then(|s| s.assoc.iter().find(|a| &*a.0 == name)) else { if self.slots(t) > 0 { self.involved(at) } return (t, vec![]) };
            let mut out = vec![];
            self.annotate(written, t, Names { of: sym, env: &env, named: &named, types: &types, calls: false, own: false, anon: Anon::New, sound: false, at, hidden: None }, &mut out);
            if let Some(key) = key { self.projections.insert(key, out.clone()); }
            return (t, out);
        }
        // Nothing says what it is: it follows from these types.
        if is_param(t) && let Some((of, own)) = &self.tt.params[(t - PARAM) as usize].of && of.of == is.of && **own == *name {
            let mut run = if self.tt.is_opaque(t) { runs[0].clone() } else { self.rigid_run(t).into_iter().take(1).collect() };
            run.extend(runs[1..].iter().flatten());
            if self.tt.is_opaque(t) { for (r, quiet) in run.iter_mut().zip(self.veil(t).to_vec()) { if quiet && *r < EACH { *r = self.hushed(*r, at) } } }
            return (t, run);
        }
        if self.slots(t) == 0 { return (t, vec![]) }
        // A bound says what it is.
        for g in self.given(&is, &runs[0], 0) {
            let Some((_, written)) = g.by.assoc.iter().find(|a| &*a.0 == name) else { continue };
            for (a, b) in g.runs.iter().zip(runs) { self.equate(a, b, at) }
            let (mut out, outer) = (vec![], self.declared_here.replace((false, g.each)));
            self.annotate(written, t, g.n.names(at), &mut out);
            self.declared_here = outer;
            return (t, out);
        }
        if is_param(t) {
            // Only its own region is known.
            if self.slots(t) > 1 { self.involved(at) }
            return (t, self.rigid_run(t));
        }
        self.unknown(at);
        (t, vec![])
    }

    /// A dyn value carries the lifetimes and then the arguments of its trait after the object lifetime. A
    /// supertrait can reorder or wrap these arguments, just like a written bound.
    fn object_arguments(&mut self, is: &Trait, runs: &[Vec<u32>], at: (u32, u32)) {
        if is.args.len() < 2 && self.lives_of(is.of) == 0 || instance::calls(is.of).is_some() { return }
        let Some(root) = self.tt.object_traits(self.tt.vars.settle(is.args[0])).into_iter().next() else { return self.unknown(at) };
        let mut stored = vec![runs[0].clone()];
        let Some((lives, mut rest)) = runs[0].get(1..).and_then(|r| r.split_at_checked(self.lives_of(root.of))) else { return self.unknown(at) };
        for t in &root.args[1..] {
            let Some((part, more)) = rest.split_at_checked(self.slots(*t)) else { return self.unknown(at) };
            stored.push(part.to_vec());
            rest = more;
        }
        stored.push(lives.to_vec());
        let mut paths = vec![];
        self.climb(&root, stored, None, is, &mut paths, &[], 0, &mut vec![]);
        if paths.is_empty() { return self.unknown(at) }
        for (path, ..) in paths {
            for (a, b) in path.iter().zip(runs).skip(1) { self.equate(a, b, at) }
        }
    }

    /// If an `impl` is the reason for a trait: which, and what its lifetimes and types stand for.
    #[allow(clippy::type_complexity)]
    pub(super) fn proven(&mut self, is: &Trait, runs: &[Vec<u32>], at: (u32, u32), depth: u32) -> Option<(SymId, Vec<Tv>, Vec<u32>, Vec<Vec<u32>>)> {
        let (sym, env) = match self.tt.ask(is, 0) {
            Answer::Yes(Reason::Impl(sym, env)) => (sym, env),
            Answer::Yes(Reason::Given) => { self.by_bound(is, runs, at); return None }
            Answer::Yes(Reason::Built) if self.tt.is_object(self.tt.vars.settle(is.args[0])) => {
                self.object_arguments(is, runs, at);
                return None;
            }
            Answer::Yes(Reason::Built) if let Some(k @ (Known::PartialEq | Known::PartialOrd)) = instance::known(is.of) => {
                let all = [0, 1].map(|i| runs[i].iter().map(|r| (*r, true)).collect::<Vec<_>>());
                self.alike([is.args[0], is.args[1]], [&all[0], &all[1]], k == Known::PartialOrd, at);
                if self.tt.custom_for_some() { for i in 0..2 { self.by_hand(is.args[i], &mut &runs[i][..], &[k], at, depth) } }
                return None;
            }
            Answer::Yes(Reason::Built) if let Some(k) = instance::known(is.of) => {
                if self.tt.custom_for_some() { self.by_hand(is.args[0], &mut &runs[0][..], &[k], at, depth) }
                return None;
            }
            // Numbers and texts, whose lifetimes do not matter.
            Answer::Yes(Reason::Built) if instance::operator(is.of).is_some() => return None,
            // Nothing says how the types belong together.
            _ => { if runs[1..].iter().any(|r| !r.is_empty()) { self.involved(at) } return None }
        };
        while let Some(w) = self.tt.wants.pop() { self.tt.satisfy(&w, 0); }
        let Some(sig) = self.tt.impl_sig(sym) else { self.unknown(at); return None };
        let g = &sig.around.gen_;
        let mut found = Found { named: vec![NONE; g.lives.len()], types: vec![None; g.types.len()], env, at, std: is_std(sym), loose: false };
        for (i, run) in runs.iter().enumerate().take(is.args.len()) {
            self.meet(header(sig, i), is.args[i], &mut &run[..], &mut found);
        }
        for (l, r) in sig.of.lives.iter().zip(runs.get(is.args.len()).into_iter().flatten()) {
            match *l {
                ANON => {}
                crate::written::STATIC => self.equate(&[ALWAYS], &[*r], at),
                l => { let old = &mut found.named[(l - crate::written::FIRST) as usize]; if *old == NONE { *old = *r } else { let old = *old; self.equate(&[old], &[*r], at) } }
            }
        }
        let Found { named, types, env, loose, .. } = found;
        let named: Vec<u32> = named.into_iter().map(|r| if r == NONE { self.l.region(NONE) } else { r }).collect();
        let types: Vec<Vec<u32>> = types.into_iter().zip(&env).map(|(r, t)| r.unwrap_or_else(|| self.new_run(*t))).collect();
        // `meet` only finds what the names stand for. What it did not follow must be what the header says too.
        if loose {
            for (i, run) in runs.iter().enumerate().take(is.args.len()) {
                let mut out = vec![];
                self.annotate(header(sig, i), is.args[i], Names { of: sym, env: &env, named: &named, types: &types, calls: false, own: false, anon: Anon::New, sound: false, at, hidden: None }, &mut out);
                self.equate(&out, run, at);
            }
        }
        let asks = !is_std(is.of) && self.tt.trait_sig(is.of).is_some_and(|t| !t.supers.is_empty());
        // In e.g. Filter, both I: Iterator and FnMut(&I::Item) require the
        // same bounds on I, and several traits may ask for the same one. What could not be followed to its end is reported already.
        if !g.bounds.is_empty() || asks {
            let key = Bounds { sym, env: env.iter().map(|t| self.tt.vars.settle(*t)).collect(), named: named.clone(), types: types.clone(), at };
            if !self.checked_bounds.insert(key) { return Some((sym, env, named, types)) }
        }
        // Each parent has its own impl. Its lifetimes must agree with what
        // the child promises, both at object creation and in generic calls.
        if asks && let Some(t) = self.tt.trait_sig(is.of) {
            if depth == MAX_DEPTH {
                self.diags.push(diag("unsupported", at.0, at.1, "too many nested trait bounds to verify the supertrait lifetimes".into()));
                return None;
            }
            let n = Names { of: is.of, env: &is.args, named: runs.get(is.args.len()).map_or(&[], |v| v.as_slice()), types: runs, calls: false, own: false, anon: Anon::New, sound: false, at, hidden: None };
            // That of a type with lifetimes of its own is there because this is.
            let families = self.tt.sigs.defaults > 0;
            for parent in t.supers.iter().filter(|s| !families || !crate::families::is_family(&s.name)) { self.holds(&Type::Param(0), parent, n, depth + 1); }
        }
        if depth == MAX_DEPTH && !(g.bounds.is_empty() && g.outlives.is_empty() && g.lasting.is_empty()) {
            self.diags.push(diag("unsupported", at.0, at.1, "too many nested trait bounds to verify their lifetimes".into()));
            return None;
        }
        {
            let n = Names { of: sym, env: &env, named: &named, types: &types, calls: false, own: false, anon: Anon::New, sound: false, at, hidden: None };
            self.outlive(Some(g), n);
            for b in &g.bounds { self.bound(b, n, depth + 1) }
        }
        if self.tt.sigs.defaults > 0 && crate::families::is_family(self.tt.sigs.name(is.of)) { self.owner_lasts(is, runs, at) }
        Some((sym, env, named, types))
    }
    /// What a type with lifetimes of its own asks for, as in `type Item<'a> where Self: 'a`. For a lifetime that is new for each
    /// call, rustc wants it for every one, and so for ever.
    #[cold]
    fn owner_lasts(&mut self, is: &Trait, runs: &[Vec<u32>], at: (u32, u32)) {
        let (Some(t), Some(lives)) = (self.tt.trait_sig(is.of), runs.get(is.args.len())) else { return };
        for (ty, l) in &t.around.gen_.lasting {
            let Type::Param(i) = ty else { continue };
            let to = match self.life(*l, lives) { NOBODY => continue, l if l >= EACH => ALWAYS, l => l };
            for r in self.kept_in(is.args[*i as usize], &runs[*i as usize]) { if r < EACH { self.l.flow(r, to, at) } else if r != NOBODY { self.involved(at) } }
        }
    }
    /// A `&mut dyn` can be one for a shorter time where it is passed on, but not where it is looked at.
    pub(super) fn has_mut_dyn(&self, t: Tv) -> bool {
        self.tt.any(&self.tt.vars, t, &|t| self.tt.get(t).is_some_and(|d| d.kind == T::RefMut && self.tt.is_object(self.tt.vars.settle(d.elem))))
    }
    /// Values of these types are compared. What is told apart by its type alone, as an `Option` or a
    /// struct, is only compared with the very same type, and so with the same lifetimes. With each region
    /// stands whether it must stay as it is, or may be a shorter one here.
    pub(super) fn alike(&mut self, types: [Tv; 2], mut runs: [&[(u32, bool)]; 2], order: bool, at: (u32, u32)) {
        let mut types = types.map(|t| self.tt.vars.settle(t));
        let led = |f: &Self, t: Tv| t != REF_STR && f.tt.is_ref(t);
        let exact = types.map(|t| self.has_mut_dyn(t));
        let list = |f: &Self, t: Tv| matches!(f.tt.kind(t), Some(T::Vec | T::Array | T::Slice));
        loop {
            let refs = types.map(|t| led(self, t));
            let through = refs == [true; 2] || !order && (0..2).any(|i| refs[i] && list(self, types[1 - i]));
            if !through && (order || !types.iter().all(|t| list(self, *t))) { break }
            for i in 0..2 {
                if through && !refs[i] { continue }
                if through { runs[i] = runs[i].get(1..).unwrap_or(&[]) }
                types[i] = self.tt.get(types[i]).map_or(ERR, |d| self.tt.vars.settle(d.elem));
            }
        }
        if types[0] < STRUCT || types[0] == REF_STR { return }
        if !self.tt.same(types[0], types[1]) {
            let is = Trait { of: instance::known_sym(if order { Known::PartialOrd } else { Known::PartialEq } as usize), args: types.to_vec() };
            if types.iter().any(|t| self.tt.as_struct(*t).is_some_and(|s| !is_std(s.sym))) && matches!(self.tt.ask(&is, 0), Answer::Yes(Reason::Impl(..))) { self.proven(&is, &runs.map(|r| r.iter().map(|r| r.0).collect()), at, 0); }
            return;
        }
        if runs[0].len() != runs[1].len() { return self.involved(at) }
        for (&(a, x), &(b, y)) in runs[0].iter().zip(runs[1]) {
            if x || exact[0] { self.l.flow(b, a, at) }
            if y || exact[1] { self.l.flow(a, b, at) }
        }
    }
    /// Something built in does with a value of type `t` what one of these traits says. If an `impl`
    /// of the program is asked for it, that must be for these lifetimes.
    pub(super) fn by_hand(&mut self, t: Tv, run: &mut &[u32], known: &[Known], at: (u32, u32), depth: u32) {
        let t = self.tt.vars.settle(t);
        let (this, rest) = run.split_at(self.slots(t).min(run.len()));
        *run = rest;
        let mut inner = this;
        // What is in it, and what that must do for it.
        let parts: Vec<(Tv, Vec<Known>)> = if let Some(s) = self.tt.as_struct(t) {
            let (custom, lives) = (s.custom, s.lives as usize);
            let parts = if s.object { vec![] } else if s.closure.is_some() {
                let copied: Vec<Known> = known.iter().copied().filter(|k| *k == Known::Clone).collect();
                self.tt.fields_of(s).iter().map(|f| (f.ty, copied.clone())).collect()
            } else { s.args.iter().enumerate().map(|(i, a)| (*a, known.iter().copied().filter(|k| self.tt.needs_of(s, i, *k)).collect())).collect() };
            for k in known.iter().filter(|k| custom & k.bit() != 0) {
                let count = 1 + matches!(k, Known::PartialEq | Known::PartialOrd) as usize;
                let is = Trait { of: instance::known_sym(*k as usize), args: vec![t; count] };
                // Of `==` and `<` it may only have one.
                if !matches!(self.tt.ask(&is, 0), Answer::No) { self.proven(&is, &vec![this.to_vec(); count], at, depth); }
            }
            inner = this.get(lives..).unwrap_or(&[]);
            parts
        } else {
            match self.tt.get(t) {
                Some(d) if d.kind.is_compound() => {
                    let all: Vec<Known> = known.iter().copied().filter(|k| *k != Known::Default || d.kind == T::Tuple).collect();
                    self.tt.parts_of(d).iter().map(|p| (*p, all.clone())).collect()
                }
                Some(d) if self.tt.vars.settle(d.elem) >= STRUCT => {
                    if self.tt.is_ref(t) { inner = this.get(1..).unwrap_or(&[]) }
                    // A copy of a `&` leads to the same, and a list may be empty.
                    let all = known.iter().copied().filter(|k| match k { Known::Clone => d.kind != T::Ref, Known::Default => d.kind == T::Array, _ => true }).collect();
                    vec![(d.elem, all)]
                }
                _ => vec![],
            }
        };
        for (p, known) in parts { if known.is_empty() { inner = inner.get(self.slots(p)..).unwrap_or(&[]) } else { self.by_hand(p, &mut inner, &known, at, depth) } }
    }
    /// Find out what the lifetimes and types in `t` stand for if it is `is`, whose next regions
    /// are `run`.
    fn meet(&mut self, t: &Type, is: Tv, run: &mut &[u32], found: &mut Found) {
        let is = self.tt.vars.settle(is);
        let mut life = |f: &mut Self, l: Lt, run: &mut &[u32]| {
            let Some((&r, rest)) = run.split_first() else { return };
            *run = rest;
            // One that a function in it declares itself is nobody else's.
            if l >= crate::written::BOUND { return }
            let known = match l { ANON => return, crate::written::STATIC | LINK => Some(ALWAYS), l => found.named.get((l - crate::written::FIRST) as usize).copied().filter(|r| *r != NONE) };
            match known { Some(k) => f.equate(&[k], &[r], found.at), None => found.named[(l - crate::written::FIRST) as usize] = r }
        };
        let whole = instance::expand_alias(self.tt.sigs, found.std, t);
        found.loose |= matches!(whole, std::borrow::Cow::Owned(_));
        let t = &*whole;
        let args: Vec<Tv> = match (self.tt.as_struct(is), self.tt.get(is)) {
            (Some(s), _) => s.args.clone(),
            (_, Some(d)) if d.kind.is_compound() => self.tt.parts_of(d).to_vec(),
            (_, Some(d)) => vec![d.elem],
            _ => vec![],
        };
        let parts: Vec<&Type> = match t {
            Type::Param(i) => {
                let (this, rest) = run.split_at(self.slots(is).min(run.len()));
                *run = rest;
                if let Some(old) = found.types[*i as usize].clone() { self.equate(&old, this, found.at) } else { found.types[*i as usize] = Some(this.to_vec()) }
                return;
            }
            Type::Ref(l, inner) | Type::RefMut(l, inner) => {
                life(self, *l, run);
                if let Type::Dyn(of) = &**inner && of.1 == LINK { return self.meet(&Type::Dyn(Box::new((of.0.clone(), *l, of.2.clone(), of.3))), args[0], run, found) }
                vec![inner]
            }
            Type::Slice(t) | Type::Vec(t) | Type::Option(t) => vec![t],
            Type::Array(a) => vec![&a.0],
            Type::Tuple(parts) => parts.iter().collect(),
            Type::Result(both) => vec![&both.0, &both.1],
            Type::Of(of) => {
                let lives = self.tt.as_struct(is).map_or(0, |s| s.lives);
                for i in 0..lives { life(self, of.lives.get(i as usize).copied().unwrap_or(ANON), run) }
                of.args.iter().collect()
            }
            Type::Dyn(of) if self.tt.is_object(is) => {
                life(self, of.1, run);
                for l in self.tt.lives_of_trait(&of.0) { life(self, l, run) }
                self.tt.object_parts(&of.0)
            }
            _ => {
                let n = self.slots(is);
                found.loose |= n > 0;
                *run = &run[n.min(run.len())..];
                return;
            }
        };
        for (p, a) in parts.into_iter().zip(args) { self.meet(p, a, run, found) }
    }

    // -------------------------------------------- What can be called

    /// What a value with the regions `run` takes and gives.
    pub(super) fn signature_of(&mut self, t: Tv, run: &[u32]) -> Option<Signature> {
        let t = self.tt.vars.settle(t);
        if self.tt.is_ref(t) { let to = self.behind_type(t); return self.signature_of(to, run.get(1..)?) }
        if let Some(to) = self.tt.boxed(t) { return self.signature_of(to, run) }
        if let Some(s) = self.tt.as_struct(t) {
            let kept = s.lives as usize + self.tt.fields_of(s).iter().map(|f| self.slots(f.ty)).sum::<usize>();
            let c = &self.tt.closures[s.closure? as usize];
            let (count, types) = (self.slots(c.params), (c.params, c.ret));
            let mut all: Vec<u32> = run.get(kept..)?.to_vec();
            for (r, b) in all.iter_mut().zip(&c.binds) { if *b != 0 { *r = EACH + b - 1 } }
            let ret = all.split_off(count.min(all.len()));
            return Some(Signature { params: all, ret, types });
        }
        if !is_param(t) { return None }
        if let Some((k, n)) = self.opened(t, run) {
            let by = self.tt.generics_of(n.of)?.opaque[k as usize].iter().find(|b| self.tt.look(&b.name).is_some_and(|f| instance::calls(f.0).is_some()))?;
            return Some(self.written_call(by, n.names((0, 0))));
        }
        for (list, n) in self.relied_on() { for b in list {
            let Some((this, true)) = self.tt.inside(n.of, n.env.clone(), |tt| Some((tt.resolve(&b.ty, "", At::Fn).ok()?, tt.look(&b.of.name).is_some_and(|f| instance::calls(f.0).is_some())))) else { continue };
            if self.tt.same(this, t) { return Some(self.written_call(&b.of, n.names((0, 0)))) }
        } }
        // Or a trait of the program asks for it.
        for (list, n) in self.relied_on() { for b in list {
            if self.tt.look_trait(&b.of.name, is_std(n.of)).is_none_or(is_std) { continue }
            let found = self.tt.inside(n.of, n.env.clone(), |tt| { let this = tt.resolve_unsized(&b.ty).ok()?; tt.trait_ref(this, &b.of).ok() });
            let Some((is, _)) = found.filter(|f| self.tt.same(f.0.args[0], t)) else { continue };
            let runs = self.runs_of(run.to_vec(), Some(&b.of), &is, n.names((0, 0)));
            if let Some(s) = self.asked_call(&is, runs, 0) { return Some(s) }
        } }
        None
    }
    /// The `Fn(A) -> B` that a trait asks for.
    fn asked_call(&mut self, is: &Trait, mut runs: Vec<Vec<u32>>, depth: u32) -> Option<Signature> {
        let sig = self.tt.trait_sig(is.of).filter(|_| depth < MAX_DEPTH)?;
        let named = runs.split_off(is.args.len()).concat();
        let n = Names { of: is.of, env: &is.args, named: &named, types: &runs, calls: false, own: false, anon: Anon::New, sound: false, at: (0, 0), hidden: None };
        for s in &sig.supers {
            if self.tt.look_trait(&s.name, is_std(is.of)).is_some_and(|f| instance::calls(f).is_some()) { return Some(self.written_call(s, n)) }
            let Ok((up, _)) = self.tt.inside(is.of, is.args.clone(), |tt| tt.trait_ref(is.args[0], s)) else { continue };
            let outer = self.declared_here.replace((false, vec![]));
            let next = self.runs_of(runs[0].clone(), Some(s), &up, n);
            self.declared_here = outer;
            if let Some(s) = self.asked_call(&up, next, depth + 1) { return Some(s) }
        }
        None
    }
    /// The same for `Fn(A) -> B`, where names mean what `n` says.
    fn written_call(&mut self, of: &TraitRef, n: Names) -> Signature {
        let n = Names { calls: true, ..n };
        let of = &*self.tt.filled(of).unwrap_or(std::borrow::Cow::Borrowed(of));
        let ret = of.assoc.first().map_or(Type::default(), |a| a.1.clone());
        let types = (self.in_place(&of.args[0], n), self.in_place(&ret, n));
        let (mut params, mut out) = (vec![], vec![]);
        self.annotate(&of.args[0], types.0, n, &mut params);
        self.annotate(&ret, types.1, n, &mut out);
        Signature { params, ret: out, types }
    }
    /// How each region of a type may change.
    pub(super) fn ways_in(&mut self, t: Tv) -> Vec<Way> {
        let mut all = vec![Way::Along; self.slots(t)];
        self.each_slot(t, &mut 0, Way::Along, &mut |_, i, way| if let Some(a) = all.get_mut(i) { *a = way });
        all
    }
    /// Something of type `this` is given to what calls it as `of` says.
    fn fits_call(&mut self, this: Tv, run: &[u32], of: &TraitRef, n: Names) {
        let Some(has) = self.signature_of(this, run) else { return self.involved(n.at) };
        let want = self.written_call(of, n);
        self.agrees(has, want, true, n.at);
    }
    /// The closure `n.a` with the regions `v` as a pointer to its function, which is the node `id`.
    pub(super) fn pointed(&mut self, id: u32, n: Node, v: Val) -> Val {
        let (from, t) = (self.c.ty(n.a), self.c.ty(id));
        let to = self.fresh(t, NONE);
        self.defines(to);
        self.uses(v, self.span(id));
        let runs = [v, to].map(|v| self.regions_of(v).to_vec());
        let (Some(has), Some(want)) = (self.signature_of(from, &runs[0]), self.signature_of(t, &runs[1])) else { self.involved(self.span(id)); return to };
        self.agrees(has, want, false, self.span(id));
        to
    }
    /// The reference or `Box` `n.a` with the regions `v` as one to a `dyn`, which is the node `id`.
    pub(super) fn objected(&mut self, id: u32, n: Node, v: Val) -> Val {
        let (from, t, at) = (self.c.ty(n.a), self.c.ty(id), self.span(id));
        // An array that becomes a slice keeps all that is in it.
        if self.tt.owner(t).is_some_and(|o| self.tt.object_in(o.1).is_none()) { return v }
        let to = self.fresh(t, NONE);
        self.defines(to);
        self.uses(v, at);
        let [mut has, mut want] = [v, to].map(|v| self.regions_of(v).to_vec());
        let inner = |f: &Self, t: Tv| f.tt.vars.settle(f.tt.owner(t).map_or_else(|| f.behind_type(t), |o| o.1));
        let (mut x, mut o) = (inner(self, from), inner(self, t));
        // A cell has no lifetimes of its own.
        if !self.tt.is_object(o) && let (Some(a), Some(b)) = (self.tt.in_cell(x), self.tt.in_cell(o)) { (x, o) = (self.tt.vars.settle(a), self.tt.vars.settle(b)) }
        if self.tt.is_ref(t) {
            self.l.flow(has[0], want[0], at);
            (has, want) = (has.split_off(1), want.split_off(1));
        }
        // All that is in it lasts as long as the `dyn` says. What a closure takes and gives is not in it.
        // Of an object that is its own first lifetime: those of its trait do not matter.
        if self.tt.is_object(x) { self.l.flow(has[0], want[0], at) } else { for r in self.kept_in(x, &has) { self.l.flow(r, want[0], at) } }
        if self.tt.object_calls(o).is_some() {
            let (Some(has), Some(want)) = (self.signature_of(x, &has), self.signature_of(o, &want)) else { self.unknown(at); return to };
            self.agrees(has, want, true, at);
            return to;
        }
        let Some(mut is) = self.tt.object_traits(o).into_iter().next() else { self.unknown(at); return to };
        is.args[0] = x;
        let (lives, mut rest) = want[1..].split_at(self.lives_of(is.of).min(want.len() - 1));
        let mut runs = vec![has];
        for a in &is.args[1..] {
            let (this, more) = rest.split_at(self.slots(*a).min(rest.len()));
            runs.push(this.to_vec());
            rest = more;
        }
        runs.push(lives.to_vec());
        self.proven(&is, &runs, at, 0);
        for name in self.tt.object_names(&is) {
            let (_, found) = self.projected(is.clone(), &runs, &name, at, 0);
            let (this, more) = rest.split_at(found.len().min(rest.len()));
            self.equate(&found, this, at);
            rest = more;
        }
        to
    }
    /// What has the first signature is used as if it had the second. It is given what the second says, so what it takes
    /// goes the other way: `want` to `has` for the parameters, and `has` to `want` for the result.
    fn agrees(&mut self, has: Signature, want: Signature, same: bool, at: (u32, u32)) {
        // Of a function of an `impl` this is asked before its types are compared with those in the trait.
        if has.params.len() != want.params.len() || has.ret.len() != want.ret.len() { return self.involved(at) }
        let ways = [self.ways_in(has.types.0), self.ways_in(has.types.1)].concat();
        // A lifetime that is new for each call can be any for `has`: here it is one that fits. Those of `want` are
        // unknown, so nothing else can be the same.
        let mut each: Vec<(u32, u32)> = vec![];
        let mut own = |f: &mut Self, r: u32| if r < EACH { r } else {
            each.iter().find(|e| e.0 == r).map(|e| e.1).unwrap_or_else(|| { let new = f.l.region(NONE); each.push((r, new)); new })
        };
        let mut all = vec![];
        for (i, (&h, &w)) in has.params.iter().zip(&want.params).chain(has.ret.iter().zip(&want.ret)).enumerate() {
            let (h, along) = (own(self, h), if i < has.params.len() { Way::Against } else { Way::Along });
            if same || ways[i] == Way::Both || ways[i] != along { all.push((w, h)) }
            if same || ways[i] == Way::Both || ways[i] == along { all.push((h, w)) }
        }
        let mut fine = true;
        for &(from, to) in &all {
            if from < EACH {
                // Only what lasts for ever lasts as long as one that nobody knows.
                self.l.flow(from, if to < EACH { to } else { ALWAYS }, at);
                continue;
            }
            let (mut met, mut i) = (vec![to], 0);
            while i < met.len() {
                let r = met[i];
                i += 1;
                if each.iter().any(|e| e.1 == r) { for e in &all { if e.0 == r && !met.contains(&e.1) { met.push(e.1) } } } else { fine &= r == from }
            }
        }
        if !fine && !self.diags.iter().any(|d| (d.start, d.end) == at) {
            let m = "this must work for references of any lifetime; write a closure where it is needed, as in `|x| f(x)`, or give it the types of its parameters, as in `|x: &i32| ..`";
            self.diags.push(diag("wrong-lifetime", at.0, at.1, m.into()));
        }
    }
    /// A call of a value with this signature: the arguments from `base` on are given, and the result is
    /// what this gives.
    pub(super) fn invoked(&mut self, s: Signature, base: usize, at: (u32, u32)) -> Val {
        let mut each: Vec<(u32, u32)> = vec![];
        let mut own = |f: &mut Self, r: u32| {
            if r < EACH { return r }
            each.iter().find(|e| e.0 == r).map(|e| e.1).unwrap_or_else(|| { let new = f.l.region(NONE); each.push((r, new)); new })
        };
        let params: Vec<u32> = s.params.iter().map(|r| own(self, *r)).collect();
        let ret: Vec<u32> = s.ret.iter().map(|r| own(self, *r)).collect();
        let (types, mut from) = (self.tt.parts(self.tt.vars.settle(s.types.0), T::Tuple).to_vec(), 0);
        for (i, t) in types.into_iter().enumerate() {
            let count = self.slots(t);
            let to = self.pooled(&params[from..from + count]);
            from += count;
            if let Some(b) = self.borrows.get(base + i) {
                let (val, ty, by, at) = (b.val, b.ty, b.by, b.at);
                self.become_param(val, ty, by, to, at);
            }
        }
        for (a, b) in self.implied(s.types.0) { let [a, b] = [a, b].map(|i| params[i]); if !self.l.is_quiet(a) { self.l.flow(a, b, at) } }
        let (t, given) = (self.tt.vars.settle(s.types.1), self.pooled(&ret));
        if ret.len() < 2 && !self.tt.is_opaque(t) || given.n as usize != self.slots(t) { return given }
        // Its type demands something of what the lifetimes became for this value, if they can become shorter.
        let new = self.fresh(t, NONE);
        self.defines(new);
        self.relate(given, new, t, false, at);
        let run = self.regions_of(new).to_vec();
        self.well_formed(t, &run, at);
        new
    }
    /// The first of these regions in a type lasts at least as long as the second, because a reference
    /// leads to it.
    pub(super) fn implied(&self, t: Tv) -> Vec<(usize, usize)> {
        let (mut all, mut i) = (vec![], 0);
        self.behind_refs(t, &mut i, &mut vec![], &mut all);
        all
    }
    fn behind_refs(&self, t: Tv, i: &mut usize, refs: &mut Vec<usize>, all: &mut Vec<(usize, usize)>) {
        let t = self.tt.vars.settle(t);
        let mark = |i: &mut usize, all: &mut Vec<(usize, usize)>, refs: &[usize]| { all.extend(refs.iter().map(|r| (*i, *r))); *i += 1 };
        if let Some(d) = self.tt.get(t) {
            if t == REF_STR { return mark(i, all, refs) }
            if d.kind.is_compound() { for p in self.tt.parts_of(d) { self.behind_refs(*p, i, refs, all) } return }
            if matches!(d.kind, T::Str | T::String | T::Fault) { return }
            let is_ref = self.tt.is_ref(t);
            if is_ref { mark(i, all, refs); refs.push(*i - 1) }
            self.behind_refs(d.elem, i, refs, all);
            if is_ref { refs.pop(); }
        } else { for _ in 0..self.slots(t) { mark(i, all, refs) } }
    }
}

/// What the names in the header of an `impl` stand for, as far as that is known. `env` has the types.
/// `loose`: a part of the header was not followed.
struct Found { named: Vec<u32>, types: Vec<Option<Vec<u32>>>, env: Vec<Tv>, at: (u32, u32), std: bool, loose: bool }
/// What the header of an `impl` says for `Self`, or for argument `i` of the trait.
fn header(sig: &crate::ImplSig, i: usize) -> &Type { if i == 0 { &sig.around.this } else { sig.of.args.get(i - 1).unwrap_or(&sig.around.this) } }
