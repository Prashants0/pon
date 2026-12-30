//! What those that call a function need to know about it: worked out once for all of them.
//!
//! What a function itself does with the addresses it is given is in its body alone (`Facts`). What the functions that it
//! passes them on to do follows from equations, of which the smallest solution is taken. Its size (`Size`) counts with the
//! small functions that will be inlined into it, in a circle of functions as seen from this one. So the answers are the same
//! whoever asks and in whatever order, and release code needs to be redone only when an answer is another one.
use crate::cfg::Map;
use crate::inline::{CALL, LIMIT, MAX_BLOCKS, MAX_INSTS, MOST, weight};
use crate::mem::Lent;
use pon_ir::{CFn, Inst, IrFn, SymId, Term, Value};
use std::cell::RefCell;
use std::sync::Arc;

/// Longer bodies are not read for what they do with addresses.
const MAX_READ: usize = 2000;
/// What is heavier than this fits nowhere, whatever part of it goes away.
const MAX_WEIGHT: u32 = 1 << 16;
/// How often a body is read, for loops that move addresses from local to local.
const MAX_ROUNDS: u32 = 4;

/// What a body says without looking at another one. Sets of parameters are bits.
#[derive(Debug)]
pub struct Facts {
    /// Those whose addresses may be around after the call: stored, returned, or passed on in a way that nothing is known about.
    own: u32,
    /// They are passed on: the function, which parameter of it, and what goes there.
    calls: Vec<(SymId, u32, u32)>,
    /// Parameters and sizes of places that nobody writes during the call.
    fixed: Vec<(u32, u32)>,
    /// The parameter and size of the place where the result goes.
    out: Option<(u32, u32)>,
    /// None if it is too long to be inlined.
    size: Option<Own>,
}
/// The size of a body, with each call as a call.
#[derive(Debug)]
struct Own {
    size: Size,
    /// Those of other functions, as often as they are there.
    calls: Vec<SymId>,
    /// Whether it does not call itself but where that becomes a loop, without and with overflow checks, and whether it does at all.
    turns: [bool; 2],
    calls_itself: bool,
}

/// What the inliner decides with.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Size {
    /// `Size::NEVER` if it cannot be inlined.
    pub weight: u32,
    /// The part of the weight that reads and writes slots and parameters. It
    /// goes away if those are slots of the caller that become variables.
    pub memory: u32,
    /// The same for its own slots, most of which become variables wherever it goes.
    pub own: u32,
    /// Bytes of slots.
    pub frame: u32,
    pub has_loop: bool,
    /// Always panics, exits or runs forever.
    pub no_return: bool,
}
impl Size {
    pub const NEVER: u32 = u32::MAX;
    /// Of what nobody knows, or what is too large.
    pub const UNKNOWN: Size = Size { weight: Size::NEVER, memory: 0, own: 0, frame: 0, has_loop: false, no_return: false };
    /// Does it go into those small functions that call it?
    fn goes_along(&self) -> bool { self.weight != Size::NEVER && self.weight - self.own <= LIMIT[crate::HOT as usize] }
    /// Replace a call by what it calls, if that is small.
    fn take_in(&mut self, inner: &Size) {
        if !inner.goes_along() || self.weight == Size::NEVER { return }
        self.weight = self.weight - CALL + inner.weight;
        self.memory += inner.memory;
        self.own += inner.own;
        if self.is_heavy() { *self = Size::UNKNOWN }
    }
    /// What `take_in` adds outside of the memory never goes away again.
    fn is_heavy(&self) -> bool { self.weight > MAX_WEIGHT || self.weight - self.memory > MOST }
}

/// One of a circle of functions: its size with all that is not of the circle, and what it calls there.
struct Member { size: Size, inside: Vec<usize> }
/// The functions of a circle that are looked at for the size of one.
const MAX_LOOKS: usize = 200;
/// The size of a member, seen from the one that is asked for. A call back to one that is being counted stays a call.
fn count(at: usize, members: &[Member], seen: &mut [Option<Size>], left: &mut usize) -> Size {
    if let Some(s) = seen[at] { return s }
    if *left == 0 { return Size::UNKNOWN }
    *left -= 1;
    seen[at] = Some(Size::UNKNOWN);
    let mut s = members[at].size;
    for &c in &members[at].inside {
        if s.weight == Size::NEVER { break }
        s.take_in(&count(c, members, seen, left));
    }
    seen[at] = Some(s);
    s
}

/// Who has the answers.
pub trait Known {
    fn lent(&self, sym: SymId) -> Lent;
    fn size(&self, sym: SymId) -> Size;
}

fn own(f: &IrFn) -> Option<Own> {
    if f.insts.len() > MAX_INSTS || f.blocks.len() > MAX_BLOCKS { return None }
    let mut out = Own { size: Size { weight: 0, ..Size::UNKNOWN }, calls: vec![], turns: [true; 2], calls_itself: false };
    let s = &mut out.size;
    if !f.blocks.iter().any(|b| matches!(b.term, Term::Return(_))) { *s = Size { no_return: true, ..Size::UNKNOWN }; return Some(out) }
    s.weight = f.blocks.iter().filter(|b| matches!(b.term, Term::Branch { .. })).count() as u32;
    // Values that are the address of a slot or a parameter.
    let direct = |v: Value| match f.insts[v.0 as usize] { Inst::SlotAddr(_) => true, Inst::Get(l) => l.0 < f.param_count, _ => false };
    let slot = |v: Value| matches!(f.insts[v.0 as usize], Inst::SlotAddr(_));
    let mut turns = 0;
    let after = crate::inline::after_panics(f);
    for (n, i) in f.insts.iter().enumerate() {
        if after.get(n).is_some_and(|a| *a) {
            turns += matches!(i, Inst::Call { callee, .. } if *callee == f.sym) as usize;
            continue
        }
        s.weight += weight(i);
        match *i {
            Inst::Load { addr, .. } | Inst::Store { addr, .. } if direct(addr) => { s.memory += 1; s.own += slot(addr) as u32 }
            Inst::Copy { to, from, .. } if direct(to) && direct(from) => { s.memory += weight(i); if slot(to) && slot(from) { s.own += weight(i) } }
            Inst::Call { callee, .. } if callee == f.sym => turns += 1,
            Inst::Call { callee, .. } => out.calls.push(callee),
            _ => {}
        }
    }
    out.calls_itself = turns > 0;
    if turns > 0 { out.turns = [false, true].map(|checks| crate::build::tails(f, checks).len() == turns) }
    if s.is_heavy() { *s = Size::UNKNOWN; return Some(out) }
    s.frame = f.slots.iter().fold(0, |n, s| s.size.saturating_add(n));
    s.has_loop = turns > 0 || f.blocks.iter().any(|b| b.loop_depth > 0);
    Some(out)
}

pub fn facts(f: &IrFn) -> Facts {
    let fixed = f.promises.iter().filter(|p| !p.unique).map(|p| (p.param, p.size)).collect();
    let out = f.promises.iter().find(|p| p.out).map(|p| (p.param, p.size));
    // Nothing of a function is left that could know where its result went, whatever else it does.
    let most = !f.promises.iter().filter(|p| p.out && p.param < 32).fold(0, |m, p| m | 1 << p.param);
    let all = Facts { own: most, calls: vec![], fixed, out, size: own(f) };
    if f.insts.len() > MAX_READ || f.param_count > 32 { return all }
    // For each value and local the parameters it may be made from.
    let mut from = vec![0u32; f.insts.len()];
    let mut local: Vec<u32> = (0..f.locals.len() as u32).map(|l| if l < f.param_count { 1 << l } else { 0 }).collect();
    let (mut own, mut calls) = (0, vec![]);
    for round in 0.. {
        if round == MAX_ROUNDS { return all }
        let mut again = false;
        calls.clear();
        for (i, inst) in f.insts.iter().enumerate() {
            let of = |v: &pon_ir::Value| from[v.0 as usize];
            from[i] = match inst {
                Inst::Get(l) => local[l.0 as usize],
                Inst::Set(l, a) => {
                    let (l, a) = (&mut local[l.0 as usize], of(a));
                    again |= a & !*l != 0;
                    *l |= a;
                    0
                }
                Inst::Bin { a, b, .. } | Inst::Rotate { a, b, .. } | Inst::MulHi { a, b, .. } => of(a) | of(b),
                Inst::Not { a, .. } | Inst::Neg { a, .. } | Inst::Cast { a, .. } | Inst::Bit { a, .. } => of(a),
                Inst::Store { a, .. } => { own |= of(a); 0 }
                Inst::Atomic { args, .. } => { for a in args { own |= of(a) } 0 }
                Inst::CallAt { args, .. } => { for a in args { own |= of(a) } 0 }
                Inst::CallC { f: CFn::Realloc, args } => { own |= of(&args[0]); 0 }
                Inst::Call { callee, args, .. } => {
                    for (k, a) in args.iter().enumerate().filter(|a| of(a.1) != 0) {
                        if k < 32 { calls.push((*callee, k as u32, of(a))) } else { own |= of(a) }
                    }
                    0
                }
                _ => 0,
            };
        }
        if !again { break }
    }
    for b in &f.blocks { if let Term::Return(Some(v)) = b.term { own |= from[v.0 as usize] } }
    // What is known already asks nobody.
    calls.retain_mut(|c| { c.2 &= most & !own; c.2 != 0 });
    Facts { own: own & most, calls, ..all }
}

/// Which addresses `sym` keeps, given what is known about others. `done` hears of all that was found out on the way.
fn solve(sym: SymId, facts: &dyn Fn(SymId) -> Option<Arc<Facts>>, known: &dyn Fn(SymId) -> Option<u32>, done: &mut dyn FnMut(SymId, u32)) -> u32 {
    let Some(first) = facts(sym) else { done(sym, !0); return !0 };
    if first.calls.is_empty() { done(sym, first.own); return first.own }
    // All that has to be known for it. The next ones come behind, so going backwards most answers are there when they are needed.
    let mut place: Map<usize> = Map::default();
    place.insert(sym.0 as u64, 0);
    let mut list = vec![(sym, first.own, Some(first))];
    let mut calls: Vec<Vec<(usize, u32, u32)>> = vec![];
    while let Some((_, _, now)) = list.get(calls.len()) {
        let now = now.clone();
        calls.push(now.iter().flat_map(|f| &f.calls).map(|&(callee, k, from)| {
            let at = *place.entry(callee.0 as u64).or_insert_with(|| {
                let old = known(callee);
                let f = if old.is_some() { None } else { facts(callee) };
                list.push((callee, old.unwrap_or(f.as_ref().map_or(!0, |f| f.own)), f));
                list.len() - 1
            });
            (at, k, from)
        }).collect());
    }
    loop {
        let mut again = false;
        for i in (0..list.len()).rev() {
            let kept = calls[i].iter().filter(|c| list[c.0].1 >> c.1 & 1 != 0).fold(list[i].1, |m, c| m | c.2);
            again |= kept != list[i].1;
            list[i].1 = kept;
        }
        if !again { break }
    }
    for (s, kept, _) in &list { done(*s, *kept) }
    list[0].1
}

/// The answer for `sym`. `done` may be told the answers for others, for `known`.
pub fn lent(sym: SymId, facts: &dyn Fn(SymId) -> Option<Arc<Facts>>, known: &dyn Fn(SymId) -> Option<u32>, done: &mut dyn FnMut(SymId, u32)) -> Lent {
    let kept = known(sym).unwrap_or_else(|| solve(sym, facts, known, done));
    let (fixed, out) = facts(sym).map_or((vec![], None), |f| (f.fixed.clone(), f.out));
    Lent { sym, kept, fixed, out }
}

/// The size of `sym`. `tail`: whether tail recursion becomes a loop, and with overflow checks or not. All else is as for `lent`,
/// but no other thread may work on sizes: of functions that call each other, `known` must have the answers for all or for none.
pub fn size(sym: SymId, tail: Option<bool>, facts: &dyn Fn(SymId) -> Option<Arc<Facts>>, known: &dyn Fn(SymId) -> Option<Size>, done: &mut dyn FnMut(SymId, Size)) -> Size {
    if let Some(s) = known(sym) { return s }
    // Tarjan's strongly connected components.
    struct Open { sym: SymId, facts: Option<Arc<Facts>>, next: usize, low: usize, on: bool, at: usize, size: Size }
    let mut all: Vec<Open> = vec![];
    let mut place: Map<usize> = Map::default();
    let mut found: Map<Size> = Map::default();
    let open = |sym: SymId, all: &mut Vec<Open>| {
        let i = all.len();
        all.push(Open { sym, facts: facts(sym), next: 0, low: i, on: true, at: 0, size: Size::UNKNOWN });
        i
    };
    place.insert(sym.0 as u64, open(sym, &mut all));
    let (mut path, mut active) = (vec![0], vec![0]);
    while let Some(&i) = path.last() {
        let own = all[i].facts.clone();
        let own = own.as_ref().and_then(|f| f.size.as_ref()).filter(|o| o.size.weight != Size::NEVER);
        if let Some(&to) = own.and_then(|o| o.calls.get(all[i].next)) {
            all[i].next += 1;
            let key = to.0 as u64;
            if let Some(&j) = place.get(&key) {
                if all[j].on { all[i].low = all[i].low.min(j) }
            } else if !found.contains_key(&key) {
                if let Some(s) = known(to) { found.insert(key, s); continue }
                let j = open(to, &mut all);
                place.insert(key, j);
                path.push(j);
                active.push(j);
            }
            continue;
        }
        path.pop();
        if let Some(&up) = path.last() { all[up].low = all[up].low.min(all[i].low) }
        if all[i].low != i { continue }
        // All that it calls outside of its circle has its size.
        let first = active.iter().rposition(|&j| j == i).unwrap_or(0);
        let circle = active.split_off(first);
        for (at, &j) in circle.iter().enumerate() { all[j].at = at }
        let members: Vec<Member> = circle.iter().map(|&j| {
            let own = all[j].facts.as_ref().and_then(|f| f.size.as_ref());
            // Recursion that does not become a loop is left alone.
            let Some(o) = own.filter(|o| !o.calls_itself || tail.is_some_and(|checks| o.turns[checks as usize])) else { return Member { size: Size::UNKNOWN, inside: vec![] } };
            let mut m = Member { size: o.size, inside: vec![] };
            if m.size.weight == Size::NEVER { return m }
            for c in &o.calls {
                let key = c.0 as u64;
                match place.get(&key) { Some(&k) if all[k].on => m.inside.push(all[k].at), Some(&k) => m.size.take_in(&all[k].size), None => m.size.take_in(&found[&key]) }
            }
            m
        }).collect();
        let mut seen = vec![None; circle.len()];
        for (at, &j) in circle.iter().enumerate() {
            seen.fill(None);
            all[j].size = count(at, &members, &mut seen, &mut { MAX_LOOKS });
        }
        for j in circle { all[j].on = false; done(all[j].sym, all[j].size) }
    }
    all[0].size
}

/// For one function alone, without a place where the answers of a program are.
pub struct Alone<'a, 'b> {
    pub body: &'b dyn Fn(SymId) -> Option<&'a IrFn>,
    pub tail: Option<bool>,
    facts: RefCell<Map<Option<Arc<Facts>>>>,
    kept: RefCell<Map<u32>>,
    sizes: RefCell<Map<Size>>,
    /// Every function whose body mattered.
    pub looked: RefCell<Vec<SymId>>,
}
impl<'a, 'b> Alone<'a, 'b> {
    pub fn new(body: &'b dyn Fn(SymId) -> Option<&'a IrFn>, tail: Option<bool>) -> Self {
        Alone { body, tail, facts: RefCell::default(), kept: RefCell::default(), sizes: RefCell::default(), looked: RefCell::default() }
    }
    fn facts(&self, s: SymId) -> Option<Arc<Facts>> {
        self.facts.borrow_mut().entry(s.0 as u64).or_insert_with(|| { self.looked.borrow_mut().push(s); (self.body)(s).map(|f| Arc::new(facts(f))) }).clone()
    }
}
impl Known for Alone<'_, '_> {
    fn lent(&self, sym: SymId) -> Lent {
        lent(sym, &|s| self.facts(s), &|s| self.kept.borrow().get(&(s.0 as u64)).copied(), &mut |s, k| { self.kept.borrow_mut().insert(s.0 as u64, k); })
    }
    fn size(&self, sym: SymId) -> Size {
        size(sym, self.tail, &|s| self.facts(s), &|s| self.sizes.borrow().get(&(s.0 as u64)).copied(), &mut |s, k| { self.sizes.borrow_mut().insert(s.0 as u64, k); })
    }
}
