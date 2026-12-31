//! What fails whenever it runs: a division by zero, a number that is too large, an index that is out of bounds. rustc
//! refuses to compile that, also where nobody calls it. This knows literals, constants, and variables as far as rustc
//! follows them: one that is never borrowed and gets its value in one place has that everywhere, and one that gets
//! others too has it only up to the next place where the program may go elsewhere (`Followed` says what else counts).
//! Of a tuple, array or struct it knows the parts, as they were written, but not the parts of those. Where a condition that Pon cannot
//! judge keeps something from running, the error is `unsupported`, or none if only a variable makes it fail.
use crate::check::{Checked, children};
use crate::consts::{Typed, cast128, eval128, of_two, unary};
use crate::{Sig, diag, is_std};
use crate::list::{List, reused};
use crate::parse::*;
use crate::types::*;
use pon_ir::Diag;
use std::collections::{HashMap, HashSet};

/// What is an error only as long as no attribute says otherwise: `arithmetic_overflow` and `unconditional_panic`.
pub const TOO_LARGE: u16 = 1;
pub const PANICS: u16 = 2;
/// Numbers that do not fit their type may stay, and lose what is too much.
pub const CUT: u16 = 4;
/// Pon has no unsafe code, so this matters only for what follows.
pub const UNSAFE: u16 = 8;
pub const UNSAFE_OPS: u16 = 16;
/// So far to the left stands what `forbid` says of each of them: nothing inside may allow it again.
pub const FORBIDS: u16 = 8;

/// `body`: the node of the whole. `params`: how many of the variables are parameters.
pub fn wrong(p: &Parser, checked: &Checked, tt: &Types, body: u32, params: usize) -> Vec<Diag> {
    if p.allows_always(TOO_LARGE | PANICS) { return vec![] }
    let c = Typed { tys: &checked.tys, vars: &tt.vars, tt, wraps: None };
    // Nearly always this finds nothing. It takes every variable for one that rustc follows.
    let mut known = Known { p, c, checked, count: checked.decls.len(), of: vec![], vars: Default::default(), was: vec![], follows: Follows::All };
    if known.fails().is_empty() { return vec![] }
    report(known, checked, body, params)
}
#[cold]
fn report(all: Known, checked: &Checked, body: u32, params: usize) -> Vec<Diag> {
    let (p, c, count) = (all.p, all.c, all.count);
    let without = Known { p, c, checked, count, of: vec![], vars: Default::default(), was: vec![], follows: Follows::None }.fails();
    let mut known = Known { p, c, checked, count, of: vec![], vars: Default::default(), was: vec![], follows: Follows::Some(Followed::new(&all, checked)) };
    let found = known.fails();
    let targets: Vec<u32> = found.iter().map(|f| f.0).collect();
    let mut w = Walk { known: &known, checked, given: Given::new(p, checked, params), met: vec![None; targets.len()], left: targets.len(), targets, now: State::Runs, loops: vec![], endless: Default::default(), truths: Default::default() };
    w.given.settle(p, checked);
    w.walk(body);
    found.into_iter().zip(w.met).filter_map(|((id, m), met)| {
        let n = p.nodes[id as usize];
        // What the walk does not meet stands in the length of an array or the like, which is computed elsewhere.
        match met? {
            State::Perhaps if without.binary_search_by_key(&id, |w| w.0).is_ok() => Some(diag("unsupported", n.start, n.end, format!("{m} whenever it runs, and Pon cannot tell whether it ever does; leave it out"))),
            State::Runs => Some(diag("always-fails", n.start, n.end, format!("{m} whenever it runs"))),
            _ => None,
        }
    }).collect()
}

/// Parts of a function that stand in each other, to find those around a place: from, to, the next one around it, and what it is.
struct Nest(Vec<(u32, u32, u32, u32)>);
impl Nest {
    /// Of nodes, and something about each.
    fn new(p: &Parser, parts: impl Iterator<Item = (u32, u32)>) -> Nest {
        let mut all: Vec<_> = parts.filter(|l| l.0 != NONE).map(|(id, what)| { let n = &p.nodes[id as usize]; (n.start, n.end, NONE, what) }).collect();
        all.sort_unstable_by_key(|a| (a.0, std::cmp::Reverse(a.1), a.3));
        let mut open: Vec<u32> = vec![];
        for i in 0..all.len() {
            while open.last().is_some_and(|o| all[*o as usize].1 < all[i].1 || all[*o as usize].1 <= all[i].0) { open.pop(); }
            all[i].2 = open.last().copied().unwrap_or(NONE);
            open.push(i as u32);
        }
        Nest(all)
    }
    /// The innermost first.
    fn around(&self, at: u32) -> impl Iterator<Item = (u32, u32, u32, u32)> {
        let last = self.0.partition_point(|a| a.0 <= at);
        std::iter::successors(last.checked_sub(1).map(|i| self.0[i]), |a| self.0.get(a.2 as usize).copied()).filter(move |a| at < a.1)
    }
}

/// Which variables have known values?
enum Follows { None, All, Some(Followed) }
struct Followed {
    /// Of each variable: does rustc follow it, and then, does it get its value in one place?
    vars: Vec<Option<bool>>,
    /// What runs only sometimes, or more than once: loops, closures, and the parts of others. The nodes, and where they stand.
    forks: Vec<u32>,
    places: Nest,
    decls: Vec<u32>,
    /// Parts of a fork that rustc may look at after the other ones, and the condition: with a known one it looks only at
    /// the part that runs. A way that leaves the block of a variable makes rustc forget it, also for the parts that come later.
    later: Nest,
    /// Which of these conditions are known, as far as somebody asked.
    sure: std::cell::RefCell<HashMap<u32, bool>>,
    /// Where the program may leave a block early: from where to where, in order, and the loop that a `break` or `continue`
    /// is about. What is declared before that lives on, but after a `break` rustc first looks at what follows the loop,
    /// so in the rest of the loop it has forgotten that too.
    exits: Vec<(u32, u32, (u32, u32))>,
}
impl Followed {
    fn new(all: &Known, checked: &Checked) -> Followed {
        let p = all.p;
        // Where a variable is only read, and not borrowed.
        let mut reads = vec![false; p.nodes.len()];
        // How many places give it a value.
        let mut count = vec![0u32; checked.decls.len()];
        for n in p.nodes.iter() {
            let mut read = |ids: &[u32]| for i in ids { if *i != NONE { reads[*i as usize] = true } };
            match n.kind {
                K::Bin => read(&[n.a, n.b]),
                K::Assign | K::AssignOp => { read(&[n.b]); let a = p.nodes[n.a as usize]; if let Some(v) = root(p, n.a) && let Some(c) = count.get_mut(v as usize) { *c += 1; read(&[n.a]) } else if a.kind == K::Path && let Some(c) = count.get_mut(a.c as usize) { *c += 1; read(&[n.a]) } }
                K::Index => read(&[n.b]),
                K::Let => { read(&[n.b]); if n.b != NONE && n.c != NONE { count[n.c as usize] += 1 } }
                K::Bind => { if only_looks(p, p.extra[n.a as usize]) { read(&[n.b]) } for (d, _) in all.pairs(*n) { count[d as usize] += 1 } }
                K::Is if only_looks(p, n.a) => read(&[n.b]),
                K::Not | K::Neg | K::Cast | K::If | K::While | K::Return | K::Break => read(&[n.a]),
                K::Block => read(&[n.c]),
                // With an `if` in an arm, rustc borrows it for that.
                K::Match if p.extra[n.b as usize..(n.b + n.c * 3) as usize].chunks(3).all(|a| a[1] == NONE && only_looks(p, a[0])) => read(&[n.a]),
                K::For => read(&[n.b, if n.op != range::OTHER { p.extra[n.a as usize + 3] } else { NONE }]),
                K::Call => read(&p.extra[n.b as usize..(n.b + n.c) as usize]),
                K::Array | K::Tuple | K::Variant => read(&p.extra[n.a as usize..(n.a + n.b) as usize]),
                K::Struct => {
                    for i in 0..n.b { read(&[p.extra[(n.a + NAME as u32 + i * 4 + 3) as usize]]) }
                    if let Some((rest, _)) = p.rest_of(*n, 0) { read(&[rest]) }
                }
                _ => {}
            }
        }
        // Whoever reads a part reads what it is in, unless that is behind a reference.
        for (i, n) in p.nodes.iter().enumerate().rev() { if reads[i] && matches!(n.kind, K::Field | K::Index) && !all.is_behind(n.a) { reads[n.a as usize] = true } }
        let mut vars: Vec<Option<bool>> = count.iter().zip(&checked.decls[..]).map(|(count, d)| all.is_followed(d.ty).then_some(*count == 1)).collect();
        for (n, read) in p.nodes.iter().zip(&reads) { if n.kind == K::Path && !read && let Some(v) = vars.get_mut(n.c as usize) { *v = None } }
        // Nothing happens in a number or bool. Those of `matches!` stand where all of it does.
        let arm = |a: u32| if a != NONE && is_in(p.nodes[a as usize].kind, WRITTEN) { NONE } else { a };
        let mut forks = vec![];
        for (i, n) in p.nodes.iter().enumerate() {
            match n.kind {
                K::If => forks.extend([n.b, n.c]),
                K::And | K::Or | K::Assert => forks.push(n.b),
                K::Bind => forks.push(n.c),
                K::Match => forks.extend(p.extra[n.b as usize..(n.b + n.c * 3) as usize].chunks(3).flat_map(|a| [a[1], arm(a[2])])),
                K::While | K::For | K::Loop | K::Closure | K::AssertCmp => forks.push(i as u32),
                _ => {}
            }
        }
        forks.retain(|f| *f != NONE);
        forks.sort_unstable();
        let places = Nest::new(p, forks.iter().map(|f| (*f, *f)));
        // `!` and patterns turn the order around. May the part be visited last that runs if this is true, and the other one?
        let order = |mut c: u32| {
            let (start, mut other) = (p.nodes[c as usize].start, false);
            while p.nodes[c as usize].kind == K::Not { (c, other) = (p.nodes[c as usize].a, !other) }
            if p.nodes[..=c as usize].iter().rev().take_while(|n| n.start >= start).any(|n| matches!(n.kind, K::Not | K::Is) || other && matches!(n.kind, K::And | K::Or)) { (true, true) } else { (other, !other) }
        };
        let (mut later, mut exits) = (vec![], vec![]);
        for n in p.nodes.iter() {
            match n.kind {
                K::If => { let (yes, no) = order(n.a); if yes { later.push((n.b, n.a)) } if no { later.push((n.c, n.a)) } }
                K::While | K::And if order(n.a).0 => later.push((n.b, n.a)),
                K::Or => later.push((n.b, n.a)),
                K::Assert => later.push((n.b, NONE)),
                K::AssertCmp | K::Bind => later.push((n.c, NONE)),
                K::Match => {
                    let arms = p.extra[n.b as usize..(n.b + n.c * 3) as usize].chunks(3);
                    let on = if arms.clone().all(|a| a[1] == NONE) { n.a } else { NONE };
                    later.extend(arms.flat_map(|a| [(a[1], on), (arm(a[2]), on)]));
                }
                K::Return | K::Try => exits.push((n.start, n.end, (0, 0))),
                K::Break | K::Continue => {
                    let mut loops = places.around(n.start).map(|l| p.nodes[l.3 as usize]).filter(|n| matches!(n.kind, K::While | K::For | K::Loop));
                    exits.push((n.start, n.end, loops.nth(n.b as usize).map_or((0, 0), |l| (l.start, if n.kind == K::Break { l.end } else { 0 }))))
                }
                _ => {}
            }
        }
        exits.sort_unstable();
        Followed { vars, places, forks, decls: checked.decls.iter().map(|d| d.start).collect(), later: Nest::new(p, later.into_iter()), sure: Default::default(), exits }
    }
    /// The innermost of the forks around a place. `closures`: only of those.
    fn around(&self, p: &Parser, at: u32, closures: bool) -> Option<u32> {
        self.places.around(at).map(|f| f.3).find(|f| !closures || p.nodes[*f as usize].kind == K::Closure)
    }
    /// Does rustc know here what the variable `of` got at the node `from`?
    fn knows(&self, known: &Known, here: u32, of: u32, from: u32) -> bool {
        let p = known.p;
        let at = |id: u32| p.nodes[id as usize].start;
        let Some(once) = self.vars[of as usize] else { return false };
        if self.around(p, at(here), true) != self.around(p, self.decls[of as usize], true) { return false }
        // What may panic goes elsewhere too, so only the simplest things can stand between.
        once && !self.forgets(known, self.decls[of as usize], at(here)) || self.around(p, at(here), false) == self.around(p, at(from), false)
            && p.nodes.get(from as usize + 1..here as usize).is_some_and(|b| b.iter().zip(from + 1..).all(|(n, i)| goes_on(n) && self.forks.binary_search(&i).is_err()))
    }
    /// Is there a way between two places out of the block of what is declared at the first?
    fn leaves(&self, decl: u32, to: u32) -> bool { self.exits[self.exits.partition_point(|e| e.0 < decl)..].iter().take_while(|e| e.0 < to).any(|e| e.1 <= to && (e.2.0 <= decl || to < e.2.1)) }
    /// May rustc have left the block of a variable before it comes to a place?
    fn forgets(&self, known: &Known, decl: u32, here: u32) -> bool {
        if self.leaves(decl, here) { return true }
        // The outer conditions first: the inner ones ask for them.
        let on: Vec<u32> = self.later.around(here).take_while(|l| decl < l.0).map(|l| l.3).collect();
        on.into_iter().rev().any(|on| on == NONE || !self.is_sure(known, on))
    }
    fn is_sure(&self, known: &Known, on: u32) -> bool {
        let found = self.sure.borrow().get(&on).copied();
        // Until its value is found it is not known, also where that leads back here.
        found.unwrap_or_else(|| { self.sure.borrow_mut().insert(on, false); let sure = known.get(on).is_some(); self.sure.borrow_mut().insert(on, sure); sure })
    }
}

/// Does a pattern borrow nothing of what it is for?
fn only_looks(p: &Parser, id: u32) -> bool {
    let q = p.pats[id as usize];
    let (first, step) = if q.kind == P::Struct { (3, 4) } else { (0, 1) };
    match q.kind {
        P::Wild | P::Value | P::Range | P::Rest => true,
        P::Bind => q.flags & (BY_REFERENCE | IMPLICIT) == 0 && matches!(p.extra[q.a as usize + 3], NONE),
        P::Tuple | P::Struct | P::List | P::Or => (0..q.b).all(|i| only_looks(p, p.extra[(q.a + first + i * step) as usize])),
        _ => false,
    }
}
/// The variable that this is a part of.
fn root(p: &Parser, mut id: u32) -> Option<u32> {
    if !matches!(p.nodes[id as usize].kind, K::Field | K::Index) { return None }
    while matches!(p.nodes[id as usize].kind, K::Field | K::Index) { id = p.nodes[id as usize].a }
    Some(p.nodes[id as usize]).filter(|n| n.kind == K::Path).map(|n| n.c)
}

/// Kinds of nodes as bits, because this asks about each node of a program.
const fn set(kinds: &[K]) -> u64 { let (mut s, mut i) = (0, 0); while i < kinds.len() { s |= 1 << kinds[i] as u32; i += 1 } s }
fn is_in(k: K, set: u64) -> bool { (k as u32) < 64 && set >> k as u32 & 1 != 0 }
/// What may fail, or gives a variable or a node its value.
const LOOKS: u64 = set(&[K::Bin, K::AssignOp, K::Index, K::Neg, K::Not, K::Cast, K::Field, K::Block, K::Let, K::Assign, K::Bind]);
/// The value stands there as it is.
const WRITTEN: u64 = set(&[K::Lit, K::Const, K::Bool, K::Char, K::Float]);
/// Whose parts are known.
const MADE: u64 = set(&[K::Tuple, K::Array, K::Struct]);
/// Behind these the program always goes on.
const GOES_ON: u64 = WRITTEN | MADE | set(&[K::Field, K::Path, K::Let, K::Assign, K::Cast, K::Not, K::Block]);
/// Also behind a pattern that fits everything.
fn goes_on(n: &Node) -> bool { is_in(n.kind, GOES_ON) || n.kind == K::Bind && n.c == NONE }

/// What a variable has got at the node `at`: the value of the node `is`, with `PARTS` only the parts of that, or with `IN_LIST` a place in `Known::of`. NONE if that is not known.
#[derive(Clone, Copy)]
struct Var { at: u32, is: u32 }
reused!(Var);
const IN_LIST: u32 = 1 << 31;
const PARTS: u32 = 1 << 30;
struct Known<'k, 'a, 's> { p: &'k Parser<'a>, c: Typed<'k, 's>, checked: &'k Checked, /** How many variables there are. */ count: usize, /** The values of nodes that are made of others, in order. */ of: Vec<(u32, u128)>, /** By declaration; empty as long as nothing is known. */ vars: List<Var>, /** What variables had before that. */ was: Vec<(u32, Var)>, follows: Follows }
impl Known<'_, '_, '_> {
    /// The nodes that always fail, and why.
    fn fails(&mut self) -> Vec<(u32, String)> {
        let p = self.p;
        let mut found = vec![];
        // By far the most common are shifts and divisions of what nobody knows by a small number, which are right.
        let small = |id: u32| { let n = &p.nodes[id as usize]; n.kind == K::Lit && n.b == 0 && n.a.wrapping_sub(1) < 7 };
        // What a node consists of comes before it.
        for (id, n) in p.nodes.iter().enumerate() {
            if !is_in(n.kind, LOOKS) || n.kind == K::Bin && n.op >= CMP { continue }
            let id = id as u32;
            let looks = match n.kind {
                // Dividing and shifting may fail whatever stands on the left.
                K::Bin => self.may(n.b) && (matches!(n.op, 3 | 4 | 8 | 9) && !small(n.b) || self.may(n.a)),
                // What gets values in more than one place is known only up to the next place where the program may go elsewhere.
                K::AssignOp if self.is_kept(n.a) && {
                    let v = &mut self.vars[p.nodes[n.a as usize].c as usize];
                    let lost = p.nodes[v.at as usize + 1..id as usize].iter().any(|n| !goes_on(n));
                    if lost { v.is = NONE }
                    lost
                } => self.may(n.b) && matches!(n.op, 3 | 4 | 8 | 9) && !small(n.b),
                // The value of the part is known already.
                K::AssignOp => ({ self.loses(n.a, id); self.may(n.b) }) && (matches!(n.op, 3 | 4 | 8 | 9) && !small(n.b) || self.may(n.a)) || self.is_kept(n.a),
                K::Index => self.may(n.b),
                K::Neg | K::Not | K::Cast | K::Field => self.may(n.a),
                K::Block => n.c != NONE && self.may(n.c),
                K::Let => { if n.b != NONE && n.c != NONE && self.may(self.end(n.b)) { self.gets(n.c, n.b, id) } false }
                K::Assign => {
                    if self.is_kept(n.a) || p.nodes[n.a as usize].kind == K::Path && self.may(self.end(n.b)) {
                        // rustc makes a struct, and what a block gives, somewhere else and copies it, which nothing is known of.
                        let (of, end) = (p.nodes[n.a as usize].c, self.end(n.b));
                        if is_in(p.nodes[end as usize].kind, MADE) && (end != n.b || p.nodes[end as usize].kind == K::Struct) { self.keep(of, None, id) } else { self.gets(of, n.b, id) }
                    }
                    self.loses(n.a, id);
                    false
                }
                K::Bind => { if n.b != NONE && self.may(self.end(n.b)) { let whole = self.moves(p.extra[n.a as usize], self.c.ty(n.b)); for (d, i) in self.pairs(*n) { let v = self.part_of(n.b, i, whole); self.keep(d, v, id) } } false }
                _ => false,
            };
            if !looks { continue }
            let v = match self.find(id, *n) {
                Ok(v) => v,
                Err(m) => {
                    let what = if n.kind == K::Index || matches!(n.kind, K::Bin | K::AssignOp) && matches!(n.op, 3 | 4) { PANICS } else { TOO_LARGE };
                    if p.allowed_at(id) & what == 0 { found.push((id, m)) }
                    None
                }
            };
            if n.kind != K::AssignOp { if let Some(v) = v { self.of.push((id, v)) } } else if self.is_kept(n.a) {
                // Dividing and shifting come after a check, which may go elsewhere: what was in the variable is forgotten by then.
                self.keep(p.nodes[n.a as usize].c, v.filter(|_| !matches!(n.op, 3 | 4 | 8 | 9)), id)
            }
        }
        found
    }
    /// The variables of `let (a, b) = (1, 2)`, and which part each of them gets.
    fn pairs(&self, n: Node) -> Vec<(u32, u32)> {
        let (p, q) = (self.p, self.p.pats[self.p.extra[n.a as usize] as usize]);
        if n.b == NONE || !matches!(q.kind, P::Tuple | P::Struct | P::List) || self.is_behind(n.b) { return vec![] }
        children(p, self.c.tt, &q, self.c.ty(n.b)).into_iter().filter_map(|(i, q)| (i < BACK && p.pats[q as usize].kind == P::Bind && only_looks(p, q)).then(|| (p.pats[q as usize].b, i))).collect()
    }
    /// Does this pattern take everything out of a value of type `t` that must go away?
    fn moves(&self, q: u32, t: Tv) -> bool {
        let (tt, vars, t) = (self.c.tt, self.c.vars, self.c.vars.settle(t));
        if !tt.needs_drop(vars, t) { return true }
        let q = &self.p.pats[q as usize];
        let parts: Vec<Tv> = match q.kind {
            P::Bind => return q.flags & (BY_REFERENCE | IMPLICIT) == 0,
            P::Tuple if tt.kind(t) == Some(Kind::Tuple) => tt.get(t).map_or(vec![], |d| tt.parts_of(d).to_vec()),
            P::Struct if q.c == NONE => match tt.as_struct(t) {
                // With a `drop` of its own, it goes away as a whole.
                Some(s) if !s.marked() => tt.fields_of(s).iter().map(|f| f.ty).collect(),
                _ => return false,
            },
            _ => return false,
        };
        let taken = children(self.p, tt, q, t);
        parts.iter().enumerate().all(|(i, t)| !tt.needs_drop(vars, *t) || taken.iter().any(|(k, q)| *k == i as u32 && self.moves(*q, *t)))
    }
    /// What a block gives in the end.
    #[inline]
    fn end(&self, mut id: u32) -> u32 {
        loop { let n = &self.p.nodes[id as usize]; if n.kind == K::Block && n.c != NONE { id = n.c } else { return id } }
    }
    /// Is this a reference or the like, so that what is in it stands elsewhere?
    fn is_behind(&self, id: u32) -> bool { let t = self.c.ty(id); self.c.tt.is_ref(t) || self.c.tt.boxed(t).is_some() }
    /// Does rustc follow variables of this type? They must be small, nothing happens when they go away, and it knows how large they are.
    fn is_followed(&self, t: Tv) -> bool { (t < PRIMS || !self.c.tt.needs_drop(self.c.vars, t)) && self.is_flat(t) }
    /// The same, if nothing is left in it that must go away.
    fn is_flat(&self, t: Tv) -> bool {
        let (tt, vars) = (self.c.tt, self.c.vars);
        let t = vars.settle(t);
        t < PRIMS || (tt.as_struct(t).is_some_and(|s| s.variants.is_none() && s.closure.is_none() && !s.object) || matches!(tt.kind(t), Some(Kind::Tuple | Kind::Array)))
            && self.size(t).is_some_and(|s| s.0 < 1024)
    }
    /// Is this laid out here just as rustc does it? Those of the library and closures may be made of something else there.
    fn is_exact(&self, t: Tv) -> bool {
        let (tt, vars) = (self.c.tt, self.c.vars);
        let t = vars.settle(t);
        if t < PRIMS { return true }
        if is_param(t) { return false }
        if let Some(d) = tt.get(t) {
            return match d.kind {
                Kind::Tuple | Kind::Option | Kind::Result => tt.parts_of(d).iter().all(|p| self.is_exact(*p)),
                Kind::Array => !is_open(d.len) && self.is_exact(d.elem),
                Kind::Ref | Kind::RefMut | Kind::RefStr | Kind::Vec | Kind::String => true,
                _ => false,
            }
        }
        // What these lead to stands elsewhere, and may have one of them in it again.
        if tt.is_pointer(t) || tt.owner(t).is_some() { return true }
        tt.as_struct(t).is_some_and(|s| !s.object && s.closure.is_none() && !is_std(s.sym) && matches!(tt.sigs.signature(s.sym), Some(Sig::Struct(d)) if d.repr == 0) && tt.fields_of(s).iter().all(|f| self.is_exact(f.ty)))
    }
    /// Not less than the size and alignment that this has for rustc. None if that is not known.
    fn size(&self, t: Tv) -> Option<(u64, u64)> {
        let (tt, vars) = (self.c.tt, self.c.vars);
        let t = vars.settle(t);
        if self.is_exact(t) { let l = tt.layout(vars, t); return Some((l.size, l.align as u64)) }
        let all = |parts: &mut dyn Iterator<Item = Tv>, first: (u64, u64)| {
            let (mut size, mut align) = first;
            for p in parts {
                let s = self.size(p)?;
                size = size.checked_next_multiple_of(s.1)?.saturating_add(s.0);
                align = align.max(s.1);
            }
            Some((size.checked_next_multiple_of(align)?, align))
        };
        // Before the values of an enum stands which variant it is.
        const TAG: (u64, u64) = (16, 16);
        if is_param(t) { return None }
        if t >= PRIMS && let Some(d) = tt.get(t) {
            return match d.kind {
                Kind::Tuple => all(&mut tt.parts_of(d).iter().copied(), (0, 1)),
                Kind::Option | Kind::Result => all(&mut tt.parts_of(d).iter().copied(), TAG),
                Kind::Array if !is_open(d.len) => self.size(d.elem).map(|e| (e.0.saturating_mul(d.len), e.1)),
                Kind::Ref | Kind::RefMut | Kind::RefStr => Some((16, 8)),
                Kind::Vec | Kind::String => Some((24, 8)),
                _ => None,
            }
        }
        if let Some(s) = tt.as_struct(t) {
            if tt.is_pointer(t) { return Some((8, 8)) }
            // What these lead to stands elsewhere, and may have one of them in it again.
            if tt.owner(t).is_some() { return Some((16, 8)) }
            let plain = !s.object && s.closure.is_none() && !is_std(s.sym) && matches!(tt.sigs.signature(s.sym), Some(Sig::Struct(d)) if d.repr == 0);
            let first = if s.variants.is_some() { TAG } else { (0, 1) };
            // Those of the library and closures may be made of something else in Rust, but not of so much more.
            if !s.object && (s.closure.is_some() || is_std(s.sym)) {
                if tt.any(vars, t, &is_param) && (s.closure.is_some() || tt.sigs.name(s.sym) != "PhantomData") { return None }
                return all(&mut tt.fields_of(s).iter().map(|f| f.ty), first).map(|(size, align)| if size == 0 { (0, 1) } else { (size.saturating_mul(2).saturating_add(64), align.max(16)) })
            }
            // Those of all variants together.
            return if plain { all(&mut tt.fields_of(s).iter().map(|f| f.ty), first) } else { None }
        }
        let l = tt.layout(vars, t);
        Some((l.size, l.align as u64))
    }
    /// The value of a part of this.
    fn part(&self, id: u32, i: u32) -> Option<u128> { self.part_of(id, i, false) }
    /// `whole`: all that must go away leaves it at once, so that nothing is left to do for what is written here.
    fn part_of(&self, id: u32, i: u32, whole: bool) -> Option<u128> {
        let (p, id) = (self.p, self.end(id));
        let n = p.nodes[id as usize];
        // It is made as a whole, also where only a part of it is used.
        if is_in(n.kind, MADE) && (!(if whole { self.is_flat(self.c.ty(id)) } else { self.is_followed(self.c.ty(id)) }) || !self.c.tt.params.is_empty() && self.has_params(id, n)) { return None }
        match n.kind {
            K::Tuple | K::Array if n.kind == K::Tuple || n.op != VEC => if i < n.b { self.get(p.extra[(n.a + i) as usize]) } else { None },
            K::Struct if n.c == NONE => {
                let first = n.a as usize + NAME;
                match (0..n.b as usize).map(|f| first + f * 4).find(|f| p.extra[f + 2] == i) { Some(f) => self.get(p.extra[f + 3]), None => self.part(p.rest_of(n, 0)?.0, i) }
            }
            K::Path => { let v = self.var(n.c, id)?; if v.is & (IN_LIST | PARTS) == PARTS { self.part(v.is ^ PARTS, i) } else { None } }
            _ => None,
        }
    }
    /// Does this name parameters for types or numbers, or may a constant in it depend on them? rustc looks at no such value.
    fn has_params(&self, id: u32, n: Node) -> bool {
        let p = self.p;
        let (first, step) = if n.kind == K::Struct { (n.a as usize + NAME + 3, 4) } else { (n.a as usize, 1) };
        n.kind != K::Tuple && self.c.tt.any(self.c.vars, self.c.ty(id), &is_param)
            || (0..n.b as usize).any(|i| match p.nodes[p.extra[first + i * step] as usize] {
                Node { kind: K::Number | K::Long, .. } => true,
                // The name of a function, for types that are parameters here.
                Node { kind: K::Closure, c, .. } => self.checked.inner.get(c as usize).is_some_and(|l| l.named
                    && self.checked.calls.iter().filter(|c| c.node == l.body).flat_map(|c| &c.env).chain([&self.c.ty(l.body)]).any(|t| self.c.tt.any(self.c.vars, *t, &is_param))),
                _ => false,
            })
    }
    /// What is known of a variable at the node `here`.
    fn var(&self, of: u32, here: u32) -> Option<Var> {
        let mut v = *self.vars.get(of as usize)?;
        if v.at > here && let Some(w) = self.was.iter().rev().find(|w| w.0 == of && w.1.at < here) { v = w.1 }
        if v.is == NONE { return None }
        if let Follows::Some(f) = &self.follows && !f.knows(self, here, of, v.at) { return None }
        Some(v)
    }
    /// A part of a variable gets another value: rustc does not follow it any more.
    fn loses(&mut self, id: u32, at: u32) { if !self.vars.is_empty() && let Some(v) = root(self.p, id) && self.vars.get(v as usize).is_some_and(|v| v.is != NONE) { self.set(v, Var { at, is: NONE }) } }
    /// Is it a variable with a known value?
    #[inline]
    fn is_kept(&self, id: u32) -> bool { let n = &self.p.nodes[id as usize]; n.kind == K::Path && self.vars.get(n.c as usize).is_some_and(|v| v.is != NONE) }
    fn gets(&mut self, of: u32, value: u32, at: u32) {
        if let Follows::None = self.follows { return }
        let value = self.end(value);
        let n = &self.p.nodes[value as usize];
        if is_in(n.kind, WRITTEN) { self.set(of, Var { at, is: value }) } else if is_in(n.kind, MADE) { self.set(of, Var { at, is: value | PARTS }) } else { let v = self.get(value); self.keep(of, v, at) }
    }
    fn keep(&mut self, of: u32, v: Option<u128>, at: u32) {
        if let Follows::None = self.follows { return }
        let is = v.map_or(NONE, |v| { self.of.push((at, v)); self.of.len() as u32 - 1 | IN_LIST });
        self.set(of, Var { at, is })
    }
    #[inline]
    fn set(&mut self, of: u32, v: Var) {
        if self.vars.is_empty() { self.vars = List::filled(Var { at: 0, is: NONE }, self.count) }
        let old = std::mem::replace(&mut self.vars[of as usize], v);
        if old.is != NONE { self.was.push((of, old)) }
    }
    fn get(&self, id: u32) -> Option<u128> {
        let n = self.p.nodes[id as usize];
        match n.kind {
            K::Lit | K::Const | K::Bool | K::Char | K::Float => eval128(self.p, self.c, id).ok(),
            K::Path => {
                let v = self.var(n.c, id)?;
                if v.is & IN_LIST != 0 { Some(self.of[(v.is ^ IN_LIST) as usize].1) } else if v.is & PARTS != 0 { None } else { self.get(v.is) }
            }
            // Nothing is wrong with a comparison, so this is only asked where a condition matters.
            K::Bin if n.op >= CMP => self.find(id, n).ok()?,
            K::Bin | K::Neg | K::Not | K::Cast | K::Block | K::Field | K::Index => self.of.binary_search_by_key(&id, |k| k.0).ok().map(|i| self.of[i].1),
            _ => None,
        }
    }
    /// Can it have a known value? Nearly nothing does.
    #[inline]
    fn may(&self, id: u32) -> bool {
        let n = &self.p.nodes[id as usize];
        is_in(n.kind, WRITTEN | MADE | set(&[K::Variant])) || (if n.kind == K::Path { self.is_kept(id) } else { is_in(n.kind, set(&[K::Bin, K::Neg, K::Not, K::Cast, K::Block, K::Field, K::Index])) && (n.op >= CMP || !self.of.is_empty()) })
    }
    /// The value of a node, if that is known, or how it fails.
    fn find(&self, id: u32, n: Node) -> Result<Option<u128>, String> {
        let (p, c) = (self.p, self.c);
        Ok(match n.kind {
            K::Bin | K::AssignOp => {
                let t = c.ty(n.a);
                if t >= PRIMS || c.ty(n.b) >= PRIMS { return Ok(None) }
                let Some(b) = self.get(n.b) else { return Ok(None) };
                // Where the right side may leave the block, rustc forgets the left one too, unless it just stands there.
                let left = |f: &Followed| { let of = |id: u32| p.nodes[id as usize]; !is_in(of(n.a).kind, WRITTEN) && f.leaves(of(n.a).end, of(n.b).end) };
                let a = if let Follows::Some(f) = &self.follows && left(f) { None } else { self.get(n.a) };
                // Dividing by zero and shifting too far fail for every other number.
                if a.is_none() && !(is_int_ty(t) && matches!(n.op, 3 | 4 | 8 | 9)) { return Ok(None) }
                let v = of_two(c, n, a.unwrap_or(0), b).map_err(|e| e.2)?;
                a.map(|_| v)
            }
            K::Neg | K::Not => match self.get(n.a) { Some(v) => Some(unary(p, c, id, v).map_err(|e| e.2)?), None => None },
            K::Cast if p.nodes[n.a as usize].kind == K::Variant => eval128(p, c, id).ok(),
            K::Cast if c.ty(n.a) < PRIMS && c.ty(id) < PRIMS => self.get(n.a).map(|v| cast128(c.ty(n.a), c.ty(id), v)),
            K::Block if n.c != NONE => self.get(n.c),
            K::Field => self.part(n.a, n.b),
            K::Index => {
                let Some(i) = self.get(n.b) else { return Ok(None) };
                let mut t = c.ty(n.a);
                while let Some(d) = c.tt.get(t).filter(|_| c.tt.is_ref(t) || c.tt.boxed(t).is_some()) { t = c.vars.settle(d.elem) }
                if let Some(d) = c.tt.get(t).filter(|d| d.kind == Kind::Array && !is_open(d.len)) && i >= d.len as u128 {
                    return Err(format!("this index is out of bounds, because the len is {} but the index is {i},", d.len));
                }
                // Behind the check, only what a variable has at every place is still known.
                let of = &p.nodes[n.a as usize];
                if let Follows::Some(f) = &self.follows && of.kind == K::Path && f.vars.get(of.c as usize) != Some(&Some(true)) { return Ok(None) }
                i.try_into().ok().and_then(|i| self.part(n.a, i))
            }
            _ => None,
        })
    }
}

/// Does the program get to a place?
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum State { Never, Perhaps, Runs }
/// Is a condition true? If rustc cannot know that either, it is open.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Truth { Yes, No, Open, Perhaps }
impl State {
    fn if_so(self, t: Truth) -> State { match t { Truth::Yes | Truth::Open => self, Truth::No => State::Never, Truth::Perhaps => self.min(State::Perhaps) } }
}
impl Truth {
    fn of(b: Option<bool>) -> Truth { match b { Some(true) => Truth::Yes, Some(false) => Truth::No, None => Truth::Perhaps } }
    fn not(self) -> Truth { match self { Truth::Yes => Truth::No, Truth::No => Truth::Yes, t => t } }
    fn and(self, o: Truth) -> Truth {
        match (self, o) { (Truth::No, _) | (_, Truth::No) => Truth::No, (Truth::Yes, t) | (t, Truth::Yes) => t, (Truth::Perhaps, _) | (_, Truth::Perhaps) => Truth::Perhaps, _ => Truth::Open }
    }
}

/// How the variables get their values.
struct Given { /** The value of each that is declared with one. */ by: Vec<u32>, /** Is it sure that rustc does not know what is in it? */ open: Vec<bool> }
impl Given {
    fn new(p: &Parser, checked: &Checked, params: usize) -> Given {
        let mut open: Vec<bool> = (0..checked.decls.len()).map(|d| d < params).collect();
        for i in &checked.inner { for d in i.decls.0..i.decls.0 + i.count { open[d as usize] = true } }
        for l in p.nodes.iter().filter(|l| l.kind == K::For) {
            for i in [2, 6] { if let Some(d) = p.extra.get((l.a + i) as usize) && p.extra[(l.a + i) as usize - 2] != NONE && let Some(o) = open.get_mut(*d as usize) { *o = true } }
        }
        Given { by: vec![NONE; open.len()], open }
    }
    /// Those that get their value from others, in order.
    fn settle(&mut self, p: &Parser, checked: &Checked) {
        for l in p.nodes.iter().filter(|l| l.kind == K::Let && l.b != NONE && l.c != NONE) { (self.by[l.c as usize], self.open[l.c as usize]) = (l.b, self.is_open(p, checked, l.b)) }
    }
    /// Is it sure that rustc does not know this value?
    fn is_open(&self, p: &Parser, checked: &Checked, mut id: u32) -> bool {
        loop {
            let n = p.nodes[id as usize];
            match n.kind {
                // A parameter that never changes, what a loop counts, or a variable with such a value.
                K::Path => return checked.decls.get(n.c as usize).is_some_and(|d| !d.mutable) && self.open[n.c as usize],
                K::Call | K::Method | K::Invoke | K::Deref | K::Same | K::Table | K::Long | K::Number => return true,
                K::Bin if self.is_open(p, checked, n.b) => return true,
                K::Bin | K::Field | K::Index | K::Not | K::Neg | K::Cast => id = n.a,
                _ => return false,
            }
        }
    }
}

/// Goes through a function as it would run, and sees whether it gets to the nodes `targets`, which are in order.
struct Walk<'w, 'k, 'a, 's> {
    known: &'w Known<'k, 'a, 's>, checked: &'w Checked, given: Given,
    targets: Vec<u32>, met: Vec<Option<State>>, /** How many of them it has not met. */ left: usize, now: State,
    /// How the loops around this are left.
    loops: Vec<State>,
    /// The right sides of `&&` and `||` that never come to an end.
    endless: HashSet<u32>,
    /// What is known of each `&&` and `||`.
    truths: std::cell::RefCell<HashMap<u32, Truth>>,
}
impl Walk<'_, '_, '_, '_> {
    fn node(&self, id: u32) -> Node { self.known.p.nodes[id as usize] }
    fn is_open(&self, id: u32) -> bool { self.given.is_open(self.known.p, self.checked, id) }
    fn meets(&mut self, id: u32) { if let Ok(i) = self.targets.binary_search(&id) && self.met[i].is_none() { (self.met[i], self.left) = (Some(self.now), self.left - 1) } }
    /// Which variant is this, if it stands there or in a variable that never changes?
    fn way(&self, mut id: u32) -> Option<u32> {
        loop {
            let n = self.node(id);
            match n.kind {
                K::Variant => return Some(n.c),
                K::Nothing => return Some(0),
                K::Path if !self.checked.decls.get(n.c as usize)?.mutable => id = Some(self.given.by[n.c as usize]).filter(|b| *b != NONE)?,
                _ => return None,
            }
        }
    }
    /// Does a value have this pattern?
    fn is(&self, pat: u32, id: u32) -> Truth {
        match Truth::of(self.fits(pat, id, self.known.c.ty(id), self.known.get(id), self.way(id))) { Truth::Perhaps if self.is_open(id) => Truth::Open, t => t }
    }
    fn truth(&self, id: u32) -> Truth {
        let n = self.node(id);
        match n.kind {
            K::And | K::Or => {
                if let Some(t) = self.truths.borrow().get(&id) { return *t }
                // Whoever gets behind an endless right side has not run it.
                let (a, endless) = (self.truth(n.a), self.endless.contains(&n.b));
                let t = if n.kind == K::And { a.and(if endless { Truth::No } else { self.truth(n.b) }) } else { a.not().and(if endless { Truth::No } else { self.truth(n.b).not() }).not() };
                self.truths.borrow_mut().insert(id, t);
                t
            }
            K::Not => self.truth(n.a).not(),
            K::Block if n.b == 0 && n.c != NONE => self.truth(n.c),
            K::Is => self.is(n.a, n.b),
            _ => match self.known.get(id) { Some(0) => Truth::No, Some(_) => Truth::Yes, None if self.is_open(id) => Truth::Open, None => Truth::Perhaps },
        }
    }
    /// Does the pattern match this value of type `t`, or this variant? None if that is not known. `on`: the node, if it is one.
    fn fits(&self, pat: u32, on: u32, t: Tv, v: Option<u128>, way: Option<u32>) -> Option<bool> {
        let (p, q) = (self.known.p, self.known.p.pats[pat as usize]);
        let number = |v: u128| if is_int_ty(t) && !is_128_ty(t) { Some(crate::consts::wide(machine(t), v as u64)) } else if t == BOOL || t == CHAR { Some(v as i128) } else { None };
        let of = |id: u32| self.known.get(id).and_then(number);
        match q.kind {
            P::Wild => Some(true),
            P::Bind => match p.extra[q.a as usize + 3] { NONE => Some(true), inner => self.fits(inner, on, t, v, way) },
            P::Value => Some(number(v?)? == of(q.a)?),
            P::Range => {
                let v = number(v?)?;
                let from = if q.a == NONE { true } else { of(q.a)? <= v };
                let to = if q.b == NONE { true } else { let to = of(q.b)?; v < to || v == to && q.flags & CLOSED != 0 };
                Some(from && to)
            }
            P::Or => {
                let all: Vec<_> = (q.a..q.a + q.b).map(|i| self.fits(p.extra[i as usize], on, t, v, way)).collect();
                if all.contains(&Some(true)) { Some(true) } else if all.contains(&None) { None } else { Some(false) }
            }
            P::Tuple | P::Struct | P::List if q.kind != P::Struct || q.c == NONE => {
                let (tt, vars) = (self.known.c.tt, self.known.c.vars);
                let (mut t, mut on) = (vars.settle(t), on);
                while tt.is_ref(t) { (t, on) = (vars.settle(tt.get(t)?.elem), NONE) }
                let d = tt.get(t);
                if q.kind == P::List && d.is_none_or(|d| d.kind != Kind::Array) { return None }
                let mut all = Some(true);
                for (i, q) in children(p, tt, &q, t) {
                    let t = match d { Some(d) if d.kind == Kind::Array => d.elem, Some(d) => *tt.parts_of(d).get(i as usize)?, None => tt.fields_of(tt.as_struct(t)?).get(i as usize)?.ty };
                    let v = if on != NONE && i < BACK { self.known.part(on, i) } else { None };
                    match self.fits(q, NONE, vars.settle(t), v, None) { Some(true) => {} Some(false) => return Some(false), None => all = None }
                }
                all
            }
            P::Variant if q.c != way? => Some(false),
            P::Variant => (q.a..q.a + q.b).all(|i| { let q = p.pats[p.extra[i as usize] as usize]; matches!(q.kind, P::Wild | P::Rest) || q.kind == P::Bind && p.extra[q.a as usize + 3] == NONE }).then_some(true),
            _ => None,
        }
    }
    fn walk_if(&mut self, id: u32, t: Truth) {
        self.now = self.now.if_so(t);
        self.walk(id);
    }
    fn walk(&mut self, id: u32) {
        if id == NONE || self.left == 0 { return }
        let (p, n) = (self.known.p, self.node(id));
        let list = |a: u32, count: u32| &p.extra[a as usize..(a + count) as usize];
        match n.kind {
            K::And | K::Or => {
                self.walk(n.a);
                let (before, t) = (self.now, self.truth(n.a));
                let goes_on = if n.kind == K::And { t } else { t.not() };
                self.walk_if(n.b, goes_on);
                if self.now == State::Never { self.endless.insert(n.b); }
                self.now = before.if_so(goes_on.not()).max(self.now);
            }
            K::If => {
                // There may be any number of `else if`.
                let (mut n, mut after) = (n, State::Never);
                loop {
                    self.walk(n.a);
                    let (before, t) = (self.now, self.truth(n.a));
                    self.walk_if(n.b, t);
                    after = after.max(self.now);
                    self.now = before.if_so(t.not());
                    if n.c == NONE || self.node(n.c).kind != K::If { break }
                    n = self.node(n.c);
                }
                self.walk(n.c);
                self.now = self.now.max(after);
            }
            K::Bin => {
                // A long chain leans left.
                let mut spine = vec![id];
                while let Some(m) = spine.last().map(|m| self.node(*m).a).filter(|m| self.node(*m).kind == K::Bin) { spine.push(m) }
                self.walk(self.node(spine[spine.len() - 1]).a);
                for m in spine.into_iter().rev() {
                    self.walk(self.node(m).b);
                    self.meets(m);
                }
            }
            K::Match => {
                self.walk(n.a);
                let (t, v, way) = (self.known.c.ty(n.a), self.known.get(n.a), self.way(n.a));
                let (mut rest, mut after) = (self.now, State::Never);
                for arm in list(n.b, n.c * 3).chunks(3) {
                    let fits = self.fits(arm[0], n.a, t, v, way);
                    if fits.is_none() && !self.is_open(n.a) { rest = rest.min(State::Perhaps) }
                    self.now = if fits == Some(false) { State::Never } else { rest };
                    let sure = arm[1] == NONE || { self.walk(arm[1]); let g = self.truth(arm[1]); self.now = self.now.if_so(g); g == Truth::Yes };
                    if fits == Some(true) && sure { rest = State::Never }
                    self.walk(arm[2]);
                    after = after.max(self.now);
                }
                self.now = after;
            }
            K::Loop | K::While | K::For => {
                if n.kind == K::For { if n.op != range::OTHER { self.walk(n.b); self.walk(p.extra[n.a as usize + 3]) } else { self.walk(n.b) } }
                let t = if n.kind == K::While { self.walk(n.a); self.truth(n.a) } else { Truth::Yes };
                let before = self.now;
                self.loops.push(State::Never);
                self.walk_if(match n.kind { K::Loop => n.a, K::While => n.b, _ => n.c }, t);
                let left = self.loops.pop().unwrap_or(State::Never);
                self.now = left.max(match n.kind { K::While => before.if_so(t.not()), K::For => before, _ if n.op == BLOCK => self.now, _ => State::Never });
            }
            K::Bind => {
                self.walk(n.b);
                if n.c != NONE {
                    let (before, t) = (self.now, self.is(p.extra[n.a as usize], n.b));
                    self.walk_if(n.c, t.not());
                    self.now = before.if_so(t);
                }
            }
            K::Closure => {
                // To rustc, it is a function of its own.
                let (now, loops) = (std::mem::replace(&mut self.now, State::Runs), std::mem::take(&mut self.loops));
                self.walk(self.checked.inner[n.c as usize].body);
                (self.now, self.loops) = (now, loops);
            }
            K::Assert => {
                self.walk(n.a);
                let (before, t) = (self.now, self.truth(n.a));
                self.walk_if(n.b, t.not());
                self.now = before.if_so(t);
            }
            K::AssertCmp => { self.walk(n.a); self.walk(n.b); let now = self.now; self.walk(n.c); self.now = now }
            K::Block => { for i in list(n.a, n.b) { self.walk(*i) } self.walk(n.c) }
            // Where the value goes is looked up last.
            K::Assign | K::AssignOp => { self.walk(n.b); self.walk(n.a) }
            K::Same | K::Concat | K::Index => { self.walk(n.a); self.walk(n.b) }
            K::Part | K::Range => { if n.kind == K::Part { self.walk(n.a) } self.walk(n.b); self.walk(n.c) }
            K::Not | K::Neg | K::Cast | K::Field | K::Deref | K::Ref | K::Try | K::Object | K::Point | K::Repeat | K::Make | K::Exit | K::Return | K::Break => self.walk(n.a),
            K::Let | K::Is => self.walk(n.b),
            K::Call | K::Raw => for i in list(n.b, n.c) { self.walk(*i) },
            K::Method | K::Invoke => { self.walk(n.a); for i in list(n.b, n.c) { self.walk(*i) } }
            K::Array | K::Tuple | K::Variant | K::Print => for i in list(n.a, n.b) { self.walk(*i) },
            K::Struct => { for i in 0..n.b { self.walk(p.extra[(n.a + NAME as u32 + i * 4 + 3) as usize]) } if let Some((rest, _)) = p.rest_of(n, 0) { self.walk(rest) } }
            _ => {}
        }
        self.meets(id);
        if n.kind == K::Break && let Some(l) = self.loops.len().checked_sub(n.b as usize + 1) { self.loops[l] = self.loops[l].max(self.now) }
        if matches!(n.kind, K::Return | K::Break | K::Continue | K::Panic | K::Exit) || n.kind == K::Print && n.op == print::PANIC || self.checked.never(id, &n) { self.now = State::Never }
    }
}
