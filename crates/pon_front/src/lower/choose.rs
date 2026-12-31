//! Patterns: `match`, `if let` and the like, and `?`.
//!
//! The patterns of all arms become rows of tests on spots, which are parts of the value. From
//! the rows comes a plan: each step looks at a spot that nothing is known of yet, and goes on
//! with the rows that still fit. Steps with the same rows left are one step. So nothing is
//! tested twice, and what an arm does is there only once.
use super::*;
use crate::check::children;
use crate::consts;
use std::cell::OnceCell;
use std::collections::{HashMap, hash_map::Entry};

/// Parts of a set of numbers that are asked for at once.
const MOST_PARTS: usize = 4;

/// Where a `match` goes on.
#[derive(Clone, Copy)]
pub(super) enum Goal {
    /// Its value goes there.
    To(To),
    /// It is a condition: the labels and `base` as for `condition`.
    Fork(Label, Label, usize),
}

/// A part of the value, given by the spot it is a part of and its number there. The first
/// one is the whole value.
struct Spot { up: u32, part: u32, ty: Tv }
/// Stands for the number of a part: what the reference leads to.
const BEHIND: u32 = u32::MAX;
/// And of the length of a slice.
const LENGTH: u32 = u32::MAX - 1;

#[derive(Clone, PartialEq)]
enum Test {
    /// The number, character, bool or variant is in one of these ranges.
    In(Vec<(i128, i128)>),
    /// It is this text of `strs`.
    Text(u32),
    /// Comparisons on a float, or an opaque range test in the cut scan.
    Decimal(Vec<(CmpOp, u64)>),
    /// All of these hold for the 128-bit integer.
    Wide(Vec<(CmpOp, u128)>),
}

impl Test {
    /// Is it about just one value, which has no other form as 0.0 has?
    fn is_one(&self) -> bool {
        match self { Test::Text(_) => true, Test::Decimal(list) => matches!(list[..], [(CmpOp::Eq, n)] if n & !(1 << 63 | 1 << 31) != 0), Test::Wide(list) => matches!(list[..], [(CmpOp::Eq, _)]), Test::In(_) => false }
    }
    /// If this holds, does the other one? None: that is still open.
    fn says(&self, other: &Test) -> Option<bool> { if self == other { Some(true) } else if self.is_one() && other.is_one() { Some(false) } else { None } }
    /// The same for the same tests, and for few others.
    fn number(&self) -> u64 {
        let mix = |n: u64, by: u64| (n.rotate_left(5) ^ by).wrapping_mul(0x517C_C1B7_2722_0A95);
        match self {
            Test::In(list) => list.iter().fold(1, |n, r| mix(mix(n, r.0 as u64), r.1 as u64)),
            Test::Text(t) => mix(2, *t as u64),
            Test::Decimal(list) => list.iter().fold(3, |n, r| mix(mix(n, r.0 as u64), r.1)),
            Test::Wide(list) => list.iter().fold(4, |n, r| mix(mix(mix(n, r.0 as u64), r.1 as u64), (r.1 >> 64) as u64)),
        }
    }
}

/// What must hold for an arm, and what its names then stand for.
#[derive(Clone, Default)]
struct Row {
    arm: u32,
    /// What decides whether a spot is there comes before the tests on it.
    tests: Vec<(u32, Test)>,
    /// Declaration (binding pattern during the cut scan), spot, and whether it is a reference to that.
    names: Vec<(u32, u32, bool)>,
}

/// The value that patterns are about, and the patterns.
#[derive(Default)]
pub(super) struct Choice {
    /// The value, as it is written.
    of: u32,
    spots: Vec<Spot>,
    rows: Vec<Row>,
    /// The condition of each arm, or NONE.
    guards: Vec<u32>,
    /// Where the value is; for a reference perhaps only what it leads to.
    whole: Option<Place>,
    behind: Option<Place>,
    /// It is in no variable, so what the arms do not take of it is freed.
    temp: bool,
    /// It goes away as a whole, what is left of it: it is the last in `drops` before the names.
    loud: bool,
    /// It is a constant, whose parts are only copied.
    fixed: bool,
    /// Owning temporary in `drops` when `of` projects out of a temporary (e.g. `**Box::new(Box::new(..))`).
    owner: Option<(Place, Tv, Vec<Up>)>,
}

/// The rows that are left, each with the tests that are left.
type Rows = Vec<(u32, Rc<[u32]>)>;
/// They, and up to each of them a number for all before it and how many tests those have, once someone asks.
#[derive(Default)]
struct List { rows: Rows, sums: OnceCell<Vec<(u64, u32)>> }
/// Often all but the first of another step, which then has the same list: that keeps a `match` on many texts small.
#[derive(Clone)]
struct Left { all: Rc<List>, from: usize, to: usize, /** If one of them surely fits, it is the last. */ cut: bool }
impl std::ops::Deref for Left { type Target = [(u32, Rc<[u32]>)]; fn deref(&self) -> &Self::Target { &self.all.rows[self.from..self.to] } }
impl From<Rows> for Left { fn from(rows: Rows) -> Self { Left { from: 0, to: rows.len(), all: Rc::new(List { rows, ..List::default() }), cut: false } } }
impl PartialEq for Left { fn eq(&self, other: &Self) -> bool { self.len() == other.len() && (Rc::ptr_eq(&self.all, &other.all) && self.from == other.from || self[..] == other[..]) } }
impl Eq for Left {}
impl std::hash::Hash for Left {
    fn hash<H: std::hash::Hasher>(&self, h: &mut H) { h.write_u64(self.number()) }
}
impl Left {
    fn after_first(&self) -> Self { Left { from: self.from + 1, ..self.clone() } }
    /// The number of tests is enough of them: there may be thousands of rows for each of thousands of steps.
    fn add((sum, size): (u64, u32), (row, tests): &(u32, Rc<[u32]>)) -> (u64, u32) {
        let one = (*row as u64 ^ (tests.len() as u64) << 32).wrapping_mul(0x517C_C1B7_2722_0A95);
        (sum.wrapping_mul(Self::STEP).wrapping_add(one ^ one >> 29), size + 1 + tests.len() as u32)
    }
    const STEP: u64 = 0x9E37_79B9_7F4A_7C15;
    fn sums(&self) -> (u64, u32) {
        if self.from == 0 || self.len() <= 16 { return self.iter().fold((0, 0), Self::add) }
        let sums = self.all.sums.get_or_init(|| std::iter::once((0, 0)).chain(self.all.rows.iter().scan((0, 0), |s, r| { *s = Self::add(*s, r); Some(*s) })).collect());
        let ((a, m), (b, n)) = (sums[self.from], sums[self.to]);
        (b.wrapping_sub(a.wrapping_mul(Self::STEP.wrapping_pow(self.len() as u32))), n - m)
    }
    /// The same for the same rows, whatever list they are in.
    fn number(&self) -> u64 { self.sums().0 }
    /// Every step leaves less than the one before.
    fn size(&self) -> u32 { self.sums().1 }
}
enum Step {
    /// Every value has gone elsewhere.
    Never,
    /// This row fits. If the condition of its arm does not hold, go on with that step.
    Fits(u32, u32),
    Numbers(u32, Vec<(i128, i128, u32)>),
    /// If the first row's test holds, go on with the first step.
    Other(u32, Test, u32, u32),
}

impl Lower<'_, '_, '_> {
    // -------------------------------------------- Rows

    fn spot(&mut self, m: &mut Choice, up: u32, part: u32) -> u32 {
        if let Some(i) = m.spots.iter().position(|s| s.up == up && s.part == part) { return i as u32 }
        let t = m.spots[up as usize].ty;
        let ty = match self.tt.get(t) {
            Some(d) if part == BEHIND => d.elem,
            _ if part == LENGTH => USIZE,
            Some(d) if matches!(d.kind, Kind::Array | Kind::Slice) => if part < MIDDLE { d.elem } else if part < SPAN { t } else { let (from, to) = ends(part); self.tt.def(Kind::Array, d.elem, (to - from) as u64) },
            _ => self.field(Place::Zero, t, part).1,
        };
        m.spots.push(Spot { up, part, ty: self.c.vars.settle(ty) });
        m.spots.len() as u32 - 1
    }
    /// The first of `strs` with the same text.
    fn first_text(&mut self, s: u32) -> u32 {
        let (strs, (known, firsts)) = (&self.p.strs, &mut self.firsts);
        if strs.len() < 64 { return strs.iter().position(|o| *o == strs[s as usize]).map_or(s, |i| i as u32) }
        for (i, t) in strs.iter().enumerate().skip(*known) { if !firsts.contains_key(t) { firsts.insert(t.clone(), i as u32); } }
        *known = strs.len();
        firsts[&strs[s as usize]]
    }
    /// Add what the pattern says of a spot to each of the rows, which are several after a `|`.
    fn rows_of<const SCAN: bool>(&mut self, m: &mut Choice, id: u32, mut spot: u32, mut rows: Vec<Row>) -> Vec<Row> {
        let p = self.p.pats[id as usize];
        if p.kind == P::Bind {
            for r in &mut rows { r.names.push((if SCAN { id } else { p.b }, spot, p.flags & (BY_REFERENCE | IMPLICIT) != 0)) }
            let sub = self.p.extra[p.a as usize + 3];
            return if sub == NONE { rows } else { self.rows_of::<SCAN>(m, sub, spot, rows) };
        }
        if p.kind == P::Or && self.numbers_in(id).is_none() {
            let mut all = vec![];
            for i in 0..p.b { all.extend(self.rows_of::<SCAN>(m, self.p.extra[(p.a + i) as usize], spot, rows.clone())) }
            return all;
        }
        let mut one = id;
        while self.p.pats[one as usize].kind == P::Or { one = self.p.extra[self.p.pats[one as usize].a as usize] }
        for _ in 0..self.c.pats[one as usize].refs { spot = self.spot(m, spot, BEHIND) }
        let mut test = |spot: u32, t: Test| for r in &mut rows { r.tests.push((spot, t.clone())) };
        let t = m.spots[spot as usize].ty;
        // Rust branches on a range comparison. Even if a later literal lies
        // inside that range, the comparison's failure edge can reach it in
        // the drop analysis. Only identical comparisons rule each other out.
        if !(SCAN && p.kind == P::Range) && let Some(list) = self.numbers_in(id) {
            if list[0] != self.numbers_of(t) { test(spot, Test::In(list)) }
            return rows;
        }
        match p.kind {
            P::Value if is_float_ty(t) => test(spot, Test::Decimal(vec![(CmpOp::Eq, self.bits(p.a))])),
            P::Value if is_128_ty(t) => test(spot, Test::Wide(vec![(CmpOp::Eq, self.bits128(p.a))])),
            P::Value => {
                // The same text in several patterns is one test.
                let s = self.p.nodes[p.a as usize].a;
                test(spot, Test::Text(self.first_text(s)));
            }
            P::Range if is_128_ty(t) => {
                let mut list = vec![];
                if p.a != NONE { list.push((CmpOp::Ge, self.bits128(p.a))) }
                if p.b != NONE { list.push((if p.flags & CLOSED != 0 { CmpOp::Le } else { CmpOp::Lt }, self.bits128(p.b))) }
                test(spot, Test::Wide(list));
            }
            P::Range => {
                let mut list = vec![];
                if p.a != NONE { list.push((CmpOp::Ge, self.bits(p.a))) }
                if p.b != NONE { list.push((if p.flags & CLOSED != 0 { CmpOp::Le } else { CmpOp::Lt }, self.bits(p.b))) }
                test(spot, Test::Decimal(list));
            }
            P::Ref => return self.rows_of::<SCAN>(m, p.a, spot, rows),
            P::Tuple | P::Variant | P::Struct => {
                if p.kind != P::Tuple && p.c != NONE && self.shape(t).ways.len() > 1 { test(spot, Test::In(vec![(p.c as i128, p.c as i128)])) }
                for (part, q) in children(&self.p, &self.tt, &p, t) {
                    let inner = self.spot(m, spot, part);
                    rows = self.rows_of::<SCAN>(m, q, inner, rows);
                }
            }
            P::List => {
                if self.tt.kind(t) == Some(Kind::Slice) {
                    let given = (0..p.b).filter(|i| !self.p.is_rest(self.p.extra[(p.a + i) as usize])).count() as i128;
                    let most = if given < p.b as i128 { self.numbers_of(USIZE).1 } else { given };
                    let length = self.spot(m, spot, LENGTH);
                    if given > 0 || most == 0 { for r in &mut rows { r.tests.push((length, Test::In(vec![(given, most)]))) } }
                }
                let mut kids = children(&self.p, &self.tt, &p, t);
                let list = &self.p.extra[p.a as usize..(p.a + p.b) as usize];
                if let Some(rest) = list.iter().position(|q| self.p.is_rest(*q)) {
                    let suffix = rest + usize::from(self.p.pats[list[rest] as usize].kind != P::Rest);
                    kids[suffix..].reverse();
                }
                for (part, q) in kids {
                    // From the end, the same element is the same whatever else a pattern asks for.
                    let part = if part >> 28 == BACK >> 28 { BACK | ends(part).1 } else { part };
                    let inner = self.spot(m, spot, part);
                    rows = self.rows_of::<SCAN>(m, q, inner, rows);
                }
            }
            _ => {}
        }
        rows
    }
    /// If the pattern only asks for certain numbers or variants, which these are.
    fn numbers_in(&self, id: u32) -> Option<Vec<(i128, i128)>> {
        let p = self.p.pats[id as usize];
        // `..` has no type.
        let t = if matches!(p.kind, P::Value | P::Range | P::Variant) { self.c.vars.settle(self.c.pats[id as usize].ty) } else { UNIT };
        match p.kind {
            P::Value | P::Range if !is_single(t) || is_float_ty(t) || t == UNIT => None,
            P::Value => { let v = self.number_in(p.a); Some(vec![(v, v)]) }
            P::Range => {
                let (least, most) = self.numbers_of(t);
                let from = if p.a == NONE { least } else { self.number_in(p.a) };
                let to = if p.b == NONE { most } else { self.number_in(p.b) - (p.flags & CLOSED == 0) as i128 };
                Some(vec![(from, to)])
            }
            P::Variant if p.b == 0 && self.shape(t).ways.len() > 1 => Some(vec![(p.c as i128, p.c as i128)]),
            P::Or => {
                let refs = |id: u32| {
                    let mut id = id;
                    while self.p.pats[id as usize].kind == P::Or { id = self.p.extra[self.p.pats[id as usize].a as usize] }
                    self.c.pats[id as usize].refs
                };
                let mut all = vec![];
                for i in 0..p.b {
                    let q = self.p.extra[(p.a + i) as usize];
                    if refs(q) != refs(id) { return None }
                    all.extend(self.numbers_in(q)?);
                }
                all.sort_unstable();
                all.dedup_by(|b, a| b.0 <= a.1 + 1 && { a.1 = a.1.max(b.1); true });
                Some(all)
            }
            _ => None,
        }
    }
    /// The least and the greatest number of a type; of one with variants, those of the variants.
    fn numbers_of(&self, t: Tv) -> (i128, i128) {
        match t {
            BOOL => (0, 1),
            CHAR => (0, 0x10FFFF),
            t if t < PRIMS => { let (max, signed) = limit(t); (if signed { -(max as i128) - 1 } else { 0 }, max as i128) }
            _ => (0, self.shape(t).ways.len() as i128 - 1),
        }
    }
    fn bits(&self, e: u32) -> u64 { consts::eval(&self.p, consts::Typed { tys: &self.c.tys, vars: &self.c.vars, tt: &self.tt, wraps: None }, e).unwrap_or(0) }
    fn bits128(&self, e: u32) -> u128 { consts::eval128(&self.p, consts::Typed { tys: &self.c.tys, vars: &self.c.vars, tt: &self.tt, wraps: None }, e).unwrap_or(0) }
    fn number_in(&self, e: u32) -> i128 { consts::wide(machine(self.c.ty(e)), self.bits(e)) }

    // -------------------------------------------- The plan

    fn plan(&self, m: &Choice) -> (Vec<Step>, Vec<Left>) {
        let first = m.rows.iter().enumerate().map(|(i, r)| (i as u32, (0..r.tests.len() as u32).collect())).collect::<Rows>().into();
        let mut states = States::default();
        let mut steps = vec![];
        states.next(m, first);
        while steps.len() < states.lefts.len() {
            let left = states.lefts[steps.len()].clone();
            let step = match left.first() {
                None => Step::Never,
                Some((row, tests)) if tests.is_empty() => {
                    let guard = m.guards[m.rows[*row as usize].arm as usize] != NONE;
                    Step::Fits(*row, if guard { states.next(m, left.after_first()) } else { NONE })
                }
                Some((row, tests)) => { let first = pick(m, &left, *row, tests, &mut states); self.look(m, &left, first, &mut states) }
            };
            steps.push(step);
        }
        (steps, states.lefts)
    }
    /// Look at a spot: what is left in each case.
    fn look(&self, m: &Choice, left: &Left, (spot, test): (u32, &Test), states: &mut States) -> Step {
        // What is left of each row if its test on the spot is known to hold or not.
        let after = |holds: &dyn Fn(&Test) -> Option<bool>| -> Rows {
            left.iter().filter_map(|(row, tests)| {
                let all = &m.rows[*row as usize].tests;
                let Some(i) = tests.iter().position(|t| all[*t as usize].0 == spot && holds(&all[*t as usize].1).is_some()) else { return Some((*row, tests.clone())) };
                if holds(&all[tests[i] as usize].1) == Some(false) { return None }
                Some((*row, tests.iter().enumerate().filter(|t| t.0 != i).map(|t| *t.1).collect()))
            }).collect()
        };
        if !matches!(test, Test::In(_)) {
            if left.len() >= 16 && let Some((yes, no)) = states.run(m, left, spot, test) {
                let yes = states.next(m, yes);
                return Step::Other(spot, test.clone(), yes, states.next(m, no));
            }
            let yes = after(&|t| test.says(t));
            let again = left[1..].iter().any(|(row, tests)| tests.iter().any(|t| { let t = &m.rows[*row as usize].tests[*t as usize]; t.0 == spot && t.1 == *test }));
            let no = if again { after(&|t| if t == test { Some(false) } else { None }).into() } else { left.after_first() };
            let yes = states.next(m, yes.into());
            return Step::Other(spot, test.clone(), yes, states.next(m, no));
        }
        let (least, most) = self.numbers_of(m.spots[spot as usize].ty);
        if left.len() >= 16 {
            return self.look_sweep(m, left, spot, least, most, states);
        }
        let mut cuts = vec![least];
        for (row, tests) in left.iter() {
            for t in tests.iter() {
                if let (s, Test::In(list)) = &m.rows[*row as usize].tests[*t as usize] && *s == spot {
                    for (a, b) in list { cuts.push(*a); if *b < most { cuts.push(*b + 1) } }
                }
            }
        }
        cuts.sort_unstable();
        cuts.dedup();
        let mut cases: Vec<(i128, i128, u32)> = vec![];
        for (i, &from) in cuts.iter().enumerate() {
            let to = cuts.get(i + 1).map_or(most, |n| n - 1);
            let step = states.next(m, after(&|t| match t { Test::In(list) => Some(list.iter().any(|r| r.0 <= from && to <= r.1)), _ => None }).into());
            match cases.last_mut() { Some(c) if c.2 == step => c.1 = to, _ => cases.push((from, to, step)) }
        }
        Step::Numbers(spot, cases)
    }
    /// Sweep-line partition for `Test::In` on large matches (`O(R log R + output)` instead of `O(C * R)`).
    fn look_sweep(&self, m: &Choice, left: &Left, spot: u32, least: i128, most: i128, states: &mut States) -> Step {
        let mut always: Vec<usize> = vec![];
        let mut stripped: Vec<Option<Rc<[u32]>>> = vec![None; left.len()];
        let mut events: Vec<(i128, bool, usize)> = vec![];
        for (idx, (row, tests)) in left.iter().enumerate() {
            let all = &m.rows[*row as usize].tests;
            if let Some(ti) = tests.iter().position(|t| all[*t as usize].0 == spot && matches!(all[*t as usize].1, Test::In(_))) {
                let (_, Test::In(list)) = &all[tests[ti] as usize] else { unreachable!() };
                stripped[idx] = Some(tests.iter().enumerate().filter(|t| t.0 != ti).map(|t| *t.1).collect());
                for &(a, b) in list {
                    events.push((a, true, idx));
                    if b < most { events.push((b + 1, false, idx)) }
                }
            } else {
                always.push(idx);
            }
        }
        events.sort_unstable_by_key(|e| e.0);
        let mut active_cnt = vec![0u32; left.len()];
        let mut active: Vec<usize> = vec![];
        let mut cases: Vec<(i128, i128, u32)> = vec![];
        let mut emit = |from: i128, to: i128, active: &[usize], states: &mut States| {
            let mut sub: Rows = Vec::with_capacity(always.len() + active.len());
            let (mut ai, mut bi) = (0, 0);
            while ai < always.len() && bi < active.len() {
                if always[ai] < active[bi] {
                    let idx = always[ai];
                    sub.push((left[idx].0, Rc::clone(&left[idx].1)));
                    ai += 1;
                } else {
                    let idx = active[bi];
                    sub.push((left[idx].0, Rc::clone(stripped[idx].as_ref().unwrap())));
                    bi += 1;
                }
            }
            for &idx in &always[ai..] { sub.push((left[idx].0, Rc::clone(&left[idx].1))) }
            for &idx in &active[bi..] { sub.push((left[idx].0, Rc::clone(stripped[idx].as_ref().unwrap()))) }
            let step = states.next(m, sub.into());
            match cases.last_mut() { Some(c) if c.2 == step => c.1 = to, _ => cases.push((from, to, step)) }
        };
        let mut cur = least;
        let mut ei = 0;
        while ei < events.len() {
            let coord = events[ei].0;
            if cur < coord { emit(cur, coord - 1, &active, states) }
            while ei < events.len() && events[ei].0 == coord {
                let (_, add, idx) = events[ei];
                if add {
                    if active_cnt[idx] == 0 {
                        let pos = active.binary_search(&idx).unwrap_err();
                        active.insert(pos, idx);
                    }
                    active_cnt[idx] += 1;
                } else {
                    active_cnt[idx] -= 1;
                    if active_cnt[idx] == 0
                        && let Ok(pos) = active.binary_search(&idx)
                    {
                        active.remove(pos);
                    }
                }
                ei += 1;
            }
            cur = coord;
        }
        if cur <= most { emit(cur, most, &active, states) }
        Step::Numbers(spot, cases)
    }
    /// The variants that are known at each step, whatever way leads there.
    fn known_ways(&self, m: &Choice, steps: &[Step], lefts: &[Left]) -> Vec<Vec<(u32, u32)>> {
        let mut known: Vec<Option<Vec<(u32, u32)>>> = steps.iter().map(|_| None).collect();
        known[0] = Some(vec![]);
        let mut order: Vec<usize> = (0..steps.len()).collect();
        order.sort_by_cached_key(|i| std::cmp::Reverse(lefts[*i].size()));
        for i in order {
            let here = known[i].clone().unwrap_or_default();
            let mut tell = |to: u32, more: Option<(u32, u32)>| {
                if to == NONE { return }
                let new = here.iter().copied().chain(more);
                match &mut known[to as usize] {
                    Some(old) => { let new: Vec<_> = new.collect(); old.retain(|k| new.contains(k)) }
                    none => *none = Some(new.collect()),
                }
            };
            match &steps[i] {
                Step::Never => {}
                Step::Fits(_, other) => tell(*other, None),
                Step::Numbers(spot, cases) => for c in cases { tell(c.2, (c.0 == c.1 && m.spots[*spot as usize].ty >= PRIMS).then_some((*spot, c.0 as u32))) },
                Step::Other(_, _, yes, no) => { tell(*yes, None); tell(*no, None) }
            }
        }
        known.into_iter().map(Option::unwrap_or_default).collect()
    }
    /// What owns something when a row fits that has taken what it names: spots, or with a number
    /// a part of one.
    fn leftover(&self, m: &Choice, spot: u32, known: &[(u32, u32)], names: &[(u32, u32, bool)], out: &mut Vec<(u32, u32)>) {
        let t = m.spots[spot as usize].ty;
        if !self.tt.owns(&self.c.vars, t) || names.iter().any(|n| n.1 == spot && !n.2) { return }
        let inside = |s: u32| { let mut s = s; while s != 0 && s != spot { s = m.spots[s as usize].up } s == spot };
        let taken = names.iter().any(|n| !n.2 && n.1 != spot && inside(n.1) && self.tt.owns(&self.c.vars, m.spots[n.1 as usize].ty));
        if self.tt.kind(t) == Some(Kind::Array) {
            // What is taken out of it is forgotten there, unless that is everything.
            let gone = |i: u32| names.iter().any(|n| !n.2 && m.spots[n.1 as usize].up == spot && crate::flow::meet(m.spots[n.1 as usize].part, i));
            if !(0..self.tt.get(t).map_or(0, |d| d.len as u32)).all(gone) { out.push((spot, NONE)) }
            return;
        }
        let shape = if t < DEF || self.tt.is_compound(t) { Some(self.shape(t)) } else { None };
        let way = known.iter().find(|k| k.0 == spot).map(|k| k.1);
        let more = known.iter().any(|k| k.0 != spot && inside(k.0));
        let Some(shape) = shape.filter(|s| taken || more || way.is_some_and(|w| {
            let (first, count) = s.ways[w as usize];
            !s.parts[first as usize..][..count as usize].iter().any(|p| self.tt.owns(&self.c.vars, p.ty))
        })) else { out.push((spot, NONE)); return };
        let Some((first, count)) = (if shape.tag == Ty::Unit { Some((0, shape.parts.len() as u32)) } else { way.map(|w| shape.ways[w as usize]) }) else { out.push((spot, NONE)); return };
        for i in first..first + count {
            match m.spots.iter().position(|s| s.up == spot && s.part == i) {
                Some(s) => self.leftover(m, s as u32, known, names, out),
                // No pattern looks at it.
                _ if self.tt.owns(&self.c.vars, shape.parts[i as usize].ty) => out.push((spot, i)),
                _ => {}
            }
        }
    }

    // -------------------------------------------- Code

    /// Build decision rows without evaluating the scrutinee. NONE denotes a fallback arm.
    fn pattern_rows<const SCAN: bool>(&mut self, of: u32, arms: &[(u32, u32)]) -> Choice {
        let t = self.c.ty(of);
        let mut m = Choice { of, spots: vec![Spot { up: NONE, part: 0, ty: t }], ..Choice::default() };
        for (i, &(p, guard)) in arms.iter().enumerate() {
            m.guards.push(guard);
            let row = vec![Row { arm: i as u32, ..Row::default() }];
            let rows = if p == NONE { row } else { self.rows_of::<SCAN>(&mut m, p, 0, row) };
            m.rows.extend(rows);
        }
        // Let the number planner dispatch a set of string literals by byte
        // length before comparing their contents.
        if t == REF_STR && m.rows.len() >= 4 {
            let length = self.spot(&mut m, 0, LENGTH);
            for row in &mut m.rows {
                if let [(0, Test::Text(s))] = row.tests.as_slice() {
                    let n = self.p.strs[*s as usize].len() as i128;
                    row.tests.insert(0, (length, Test::In(vec![(n, n)])));
                }
            }
        }
        m
    }
    fn prepare(&mut self, of: u32, arms: &[(u32, u32)]) -> Choice {
        let mut m = self.pattern_rows::<false>(of, arms);
        let t = m.spots[0].ty;
        let names = || m.rows.iter().flat_map(|r| &r.names);
        let (mem, all) = (names().any(|n| n.2), names().any(|n| n.1 == 0));
        let lent = mem && !names().any(|n| n.2 && self.is_ref_mut(n.0));
        if self.is_place(of) {
            if lent { self.borrowed = whole_of(&self.p, of) }
            let before = self.drops.len();
            let p = self.raw_place(of, mem);
            m.fixed = lent && self.borrowed == NONE;
            m.whole = Some(self.stable(p, CF));
            if self.root_steps(of).is_none()
                && let Some((base_expr, steps)) = self.temp_owner_steps(of)
            {
                let bt = self.c.vars.settle(self.c.ty(base_expr));
                if let Some(owner_p) = self.owned_of_type(self.floor.min(before), bt) {
                    m.owner = Some((owner_p, bt, steps));
                }
            }
        } else if self.tt.is_ref(t) && !self.is_wide(t) && !all {
            self.keep_borrowed(self.p.nodes[of as usize]);
            let p = self.place(of, mem);
            m.behind = Some(self.stable(p, CF));
        } else if self.must_last(of) {
            // What is moved out of it is only copied, so nothing is written there.
            if let Some(p) = self.constant_place(of, true) { (m.whole, m.fixed) = (Some(self.stable(p, CF)), true) }
        } else if lent && let Some(p) = { self.borrowed = of; self.constant_place(of, true) } {
            // Nothing in it has to be freed, whatever its names take.
            (m.whole, m.fixed) = (Some(self.stable(p, CF)), true);
        } else {
            let p = self.new_place(t, mem);
            self.expr_into(of, p, t);
            // If that can be seen, what is left of it goes away when Rust says, all at once.
            let owns = self.tt.owns(&self.c.vars, t);
            m.loud = owns && self.tt.is_loud(&self.c.vars, t);
            if m.loud { self.own_temporary(p, t, false) }
            (m.whole, m.temp) = (Some(p), owns && !m.loud);
        }
        m
    }
    /// Where a spot is, for use in this block.
    fn place_of(&mut self, m: &Choice, spot: u32) -> Place {
        if spot == 0 { return m.whole.unwrap_or(Place::Zero) }
        let s = &m.spots[spot as usize];
        if s.part == BEHIND {
            if s.up == 0 && let Some(p) = m.behind { return p }
            let p = self.place_of(m, s.up);
            return self.led(p, m.spots[s.up as usize].ty);
        }
        let up = &m.spots[s.up as usize];
        // The length is in the reference.
        if s.part == LENGTH {
            let p = self.place_of(m, if up.ty == REF_STR { s.up } else { up.up });
            return Self::part(p, 8, 1);
        }
        let p = self.place_of(m, s.up);
        let Some(d) = self.tt.get(up.ty).filter(|d| matches!(d.kind, Kind::Array | Kind::Slice)) else { return self.field(p, up.ty, s.part).0 };
        let e = self.layout(self.c.vars.settle(d.elem));
        let first = match s.part { i if i < BACK => i, i => ends(i).0 };
        if s.part >> 28 != BACK >> 28 || e.scalars == 0 { return Self::element(p, e, first as u64) }
        let (len, k) = (self.length_of(m, s.up), self.constant(Ty::Usize, ends(s.part).1 as u64));
        let i = self.plain(BinOp::Sub, Ty::Usize, len, k);
        self.index_place(p, Held::Now(i), e)
    }
    /// How long the slice at a spot is.
    fn length_of(&mut self, m: &Choice, spot: u32) -> Value { let r = self.place_of(m, m.spots[spot as usize].up); self.load(Self::part(r, 8, 1), Ty::Usize) }

    /// Find the arm that fits, give its names their values, and call `body` with it. That finds
    /// in `drops` what the arm must free, first as much as this returns of what is left of the
    /// value, then its names. It ends the block, and leaves `drops` as it was before.
    fn choose(&mut self, m: &Choice, mut body: impl FnMut(&mut Self, u32, usize)) {
        let (steps, lefts) = self.plan(m);
        let (base, floor) = self.scope();
        // What is left of the value where each arm begins, if it is the same everywhere.
        let mut arms: Vec<(u32, Vec<(u32, u32)>)> = m.guards.iter().map(|_| (0, vec![])).collect();
        let known = if m.temp { self.known_ways(m, &steps, &lefts) } else { vec![] };
        for (i, s) in steps.iter().enumerate() {
            let Step::Fits(row, _) = s else { continue };
            let row = &m.rows[*row as usize];
            let mut left = vec![];
            if m.temp { self.leftover(m, 0, &known[i], &row.names, &mut left) }
            let arm = &mut arms[row.arm as usize];
            if arm.0 > 0 && arm.1 != left { left = vec![(0, NONE)] }
            *arm = (arm.0 + 1, left);
        }
        // What is moved out of an array decides in which order the rest goes away.
        let cuts = m.spots.len() > 1 && m.whole.is_some() && m.spots.iter().any(|s| self.tt.kind(s.ty) == Some(Kind::Array)) && self.tt.is_loud(&self.c.vars, m.spots[0].ty);
        let temp_all = (cuts && (m.loud || self.root_steps(m.of).is_none())).then(|| self.choice_all_cut(m, &steps)).flatten();
        let labels: Vec<Label> = steps.iter().map(|_| self.label()).collect();
        // Arms that several steps lead to, and what is in `drops` there.
        let mut shared: Vec<(u32, Label, Vec<Owned>, usize)> = vec![];
        // Place each step only after every predecessor in the decision DAG, so `split_others`
        // reaches shared fallbacks before `place_label` joins their cuts.
        let mut indeg = vec![0u32; steps.len()];
        for s in &steps {
            match s {
                Step::Never => {}
                Step::Numbers(_, cases) => for c in cases { indeg[c.2 as usize] += 1 },
                Step::Other(_, _, yes, no) => { indeg[*yes as usize] += 1; indeg[*no as usize] += 1; }
                Step::Fits(row, other) if m.guards[m.rows[*row as usize].arm as usize] != NONE => indeg[*other as usize] += 1,
                Step::Fits(..) => {}
            }
        }
        let mut todo = vec![0u32];
        while let Some(i) = todo.pop() {
            let mut go: Vec<u32> = vec![];
            if i != 0 && self.labels[labels[i as usize].0 as usize] == UNUSED {
                match &steps[i as usize] {
                    Step::Never => {}
                    Step::Numbers(_, cases) => go.extend(cases.iter().map(|c| c.2)),
                    Step::Other(_, _, yes, no) => go.extend([*yes, *no]),
                    Step::Fits(row, other) if m.guards[m.rows[*row as usize].arm as usize] != NONE => go.push(*other),
                    Step::Fits(..) => {}
                }
            } else {
                if i != 0 { self.place_label(labels[i as usize]) }
                match &steps[i as usize] {
                    Step::Never => self.end(Term::Unreachable),
                    Step::Numbers(spot, cases) => {
                        let (p, t) = (self.place_of(m, *spot), m.spots[*spot as usize].ty);
                        let alive = !self.dead;
                        let to = cases.iter().map(|c| (c.0, c.1, labels[c.2 as usize])).collect();
                        if t < PRIMS {
                            let v = if cases.len() > 1 { self.load(p, machine(t)) } else { NO_VALUE };
                            self.branch_on(v, machine(t), to);
                        } else { let shape = self.shape(t); self.branch_ways(p, &shape, to) }
                        if alive && t >= PRIMS && (cuts || self.cuts.is_some()) {
                            for c in cases { self.split_others(m, *spot, (c.0, c.1), labels[c.2 as usize], temp_all.as_ref()) }
                        }
                        go.extend(cases.iter().map(|c| c.2));
                    }
                    Step::Other(spot, test, yes, no) => {
                        let (p, t) = (self.place_of(m, *spot), m.spots[*spot as usize].ty);
                        let cond = self.holds(p, t, test);
                        self.end(Term::Branch { cond, then: labels[*yes as usize], els: labels[*no as usize] });
                        go.extend([*yes, *no]);
                    }
                    Step::Fits(row, other) => {
                        let row = &m.rows[*row as usize];
                        let (count, left) = &arms[row.arm as usize];
                        let guard = m.guards[row.arm as usize];
                        // What the condition changes behind a `&` is changed in the value itself.
                        let lent = if guard == NONE { vec![] } else { self.lend_names(m, row) };
                        self.names(m, row, &lent);
                        if guard != NONE {
                            // Until it is clear that the arm is the right one, everything stays there.
                            let whole = self.place_of(m, 0);
                            if m.temp { self.own(whole, m.spots[0].ty) }
                            let yes = self.label();
                            let inner = self.drops.len();
                            self.condition(guard, yes, labels[*other as usize], inner);
                            self.place_label(yes);
                            for (d, from, home) in lent {
                                self.homes[d as usize] = home;
                                self.copy(from, home, self.c.vars.settle(self.c.decls[d as usize].ty));
                            }
                            if m.temp { self.disown(whole) }
                            go.push(*other);
                        }
                        let guards = self.drops.split_off(base);
                        for &(spot, part) in left {
                            let (mut p, mut t) = (self.place_of(m, spot), m.spots[spot as usize].ty);
                            if part != NONE { (p, t) = self.field(p, t, part) }
                            self.own(p, t);
                        }
                        let left = self.drops.len() - base;
                        self.drops.extend(guards);
                        self.take_names(m, row, left > 0);
                        if cuts && !self.dead { self.split_choice(m, row, temp_all.as_ref()) }
                        // Variables of the condition are elsewhere each time.
                        if *count == 1 || self.has_let(guard) { body(self, row.arm, left) } else {
                            let list = self.drops.split_off(base);
                            let to = match shared.iter_mut().find(|s| s.0 == row.arm) {
                                Some(s) => { s.2 = list; s.1 }
                                None => { let to = self.label(); shared.push((row.arm, to, list, left)); to }
                            };
                            self.jump(to);
                        }
                        debug_assert!(self.drops.len() == base || m.rows.len() == 1);
                    }
                }
            }
            for j in go.into_iter().rev() {
                indeg[j as usize] -= 1;
                if indeg[j as usize] == 0 { todo.push(j) }
            }
        }
        for (arm, label, mut list, left) in shared {
            self.place_label(label);
            self.drops.append(&mut list);
            body(self, arm, left);
        }
        self.floor = floor;
    }
    fn has_let(&self, mut e: u32) -> bool {
        while e != NONE {
            let n = self.p.nodes[e as usize];
            if n.kind == K::Is || n.kind == K::And && self.has_let(n.b) { return true }
            e = if n.kind == K::And { n.a } else { NONE };
        }
        false
    }
    /// Names of parts with a `Cell` in them stand for these themselves until the condition of the arm holds.
    fn lend_names(&mut self, m: &Choice, row: &Row) -> Vec<(u32, Place, Place)> {
        let mut lent = vec![];
        for &(d, spot, by_ref) in &row.names {
            if by_ref || !self.tt.holds_cell(&self.c.vars, self.c.decls[d as usize].ty) { continue }
            let from = self.place_of(m, spot);
            let from = self.stable(from, CF);
            let home = self.variable(d);
            self.homes[d as usize] = from;
            lent.push((d, from, home));
        }
        lent
    }
    /// Give the names of a row their values, which stay where they are too, but for those in `lent`.
    fn names(&mut self, m: &Choice, row: &Row, lent: &[(u32, Place, Place)]) {
        for &(d, spot, by_ref) in &row.names {
            if lent.iter().any(|l| l.0 == d) { continue }
            let from = self.place_of(m, spot);
            let home = self.variable(d);
            if !by_ref {
                let t = self.c.vars.settle(self.c.decls[d as usize].ty);
                self.copy(from, self.own_place(home, t), t);
            } else {
                let at = self.address(from);
                let to = self.own_place(home, self.c.vars.settle(self.c.decls[d as usize].ty));
                self.store(to, Ty::Usize, at);
                let s = &m.spots[spot as usize];
                if self.tt.kind(s.ty) == Some(Kind::Slice) {
                    // All of one, or what is left between others.
                    let of = if s.part >> 28 == MIDDLE >> 28 { s.up } else { spot };
                    let mut len = self.length_of(m, of);
                    if of != spot {
                        let (front, back) = ends(s.part);
                        let less = self.constant(Ty::Usize, (front + back) as u64);
                        len = self.plain(BinOp::Sub, Ty::Usize, len, less);
                    }
                    self.store(Self::part(to, 8, 1), Ty::Usize, len);
                }
            }
        }
    }
    /// From here on the names own their values. `still`: the value itself will be freed.
    fn take_names(&mut self, m: &Choice, row: &Row, still: bool) {
        for &(d, spot, by_ref) in &row.names {
            let t = m.spots[spot as usize].ty;
            if by_ref || !self.tt.owns(&self.c.vars, t) { continue }
            if (still || !m.temp) && !m.fixed {
                let whole = self.only_part(m, spot);
                let from = self.place_of(m, whole);
                self.forget(from, m.spots[whole as usize].ty)
            }
            let dt = self.c.vars.settle(self.c.decls[d as usize].ty);
            self.own_decl(d, self.homes[d as usize], dt);
        }
    }
    /// If this part cannot say itself that it is gone: the variant that has nothing else to free, which can.
    fn only_part(&self, m: &Choice, spot: u32) -> u32 {
        if self.cuts.is_some() || !self.tt.is_silent(&self.c.vars, m.spots[spot as usize].ty) { return spot }
        let mut s = spot;
        while let Spot { up, part, .. } = m.spots[s as usize] && up != NONE && part < BACK {
            let t = m.spots[up as usize].ty;
            if self.tt.get(t).is_some_and(|d| !d.kind.is_compound()) || self.tt.boxed(t).is_some() { break }
            let shape = self.shape(t);
            let Some(&(first, count)) = shape.ways.iter().find(|w| (w.0..w.0 + w.1).contains(&part)) else { break };
            if (first..first + count).any(|i| i != part && self.tt.owns(&self.c.vars, shape.parts[i as usize].ty)) { break }
            if shape.tag != Ty::Unit { return up }
            s = up;
        }
        spot
    }
    fn is_ref_mut(&self, d: u32) -> bool { self.tt.kind(self.c.vars.settle(self.c.decls[d as usize].ty)) == Some(Kind::RefMut) }
    /// Does a text or decimal fit?
    fn holds(&mut self, p: Place, t: Tv, test: &Test) -> Value {
        match test {
            Test::Text(s) => {
                let v = self.view_at(p, t);
                let len = Length::Known(self.p.strs[*s as usize].len() as u64);
                let want = View { at: Place::Val(self.emit(Inst::StrAddr(*s)), 0), len };
                self.matches(v, want, None)
            }
            Test::Decimal(list) => {
                let ty = machine(t);
                let a = self.load(p, ty);
                let mut all = NO_VALUE;
                for &(op, b) in list {
                    let b = self.constant(ty, b);
                    let v = self.emit(Inst::Cmp { op, ty, a, b });
                    all = if all == NO_VALUE { v } else { self.plain(BinOp::And, Ty::Bool, all, v) };
                }
                all
            }
            Test::Wide(list) => {
                let signed = t == I128;
                let a = self.load128(p);
                let mut all = NO_VALUE;
                for &(op, b) in list {
                    let b = self.const128(b);
                    let v = self.cmp128(op, signed, a, b);
                    all = if all == NO_VALUE { v } else { self.plain(BinOp::And, Ty::Bool, all, v) };
                }
                all
            }
            Test::In(_) => NO_VALUE,
        }
    }

    /// Go where a number leads to. The cases follow each other without a gap, but the last may
    /// end beyond every number of the type.
    pub(super) fn branch_on(&mut self, v: Value, ty: Ty, mut cases: Vec<(i128, i128, Label)>) {
        cases.dedup_by(|b, a| a.2 == b.2 && { a.1 = b.1; true });
        let one = cases.len() <= 2 || cases.len() == 3 && cases[0].2 == cases[2].2;
        let v = if one { Held::Now(v) } else { self.keep_as(v, ty) };
        self.halves(v, ty, &cases);
    }
    fn halves(&mut self, v: Held, ty: Ty, cases: &[(i128, i128, Label)]) {
        let [first, .., last] = cases else { return self.jump(cases[0].2) };
        let number = |l: &mut Self, n: i128| l.constant(ty, n as u64);
        if cases.len() == 2 || cases.len() == 3 && first.2 == last.2 {
            // It is a certain number, or on one side of one, or between two.
            let (this, other) = if cases.len() == 3 { (cases[1], first.2) } else if first.0 == first.1 { (*first, last.2) } else if last.0 == last.1 { (*last, first.2) } else { (*first, last.2) };
            let a = self.take(v);
            let cond = if ty == Ty::Bool { a } else if cases.len() == 2 && this.0 != this.1 {
                let b = number(self, last.0);
                self.emit(Inst::Cmp { op: CmpOp::Lt, ty, a, b })
            } else { self.is_between(ty, a, this.0, this.1) };
            let (then, els) = if ty == Ty::Bool && this.0 == 0 { (other, this.2) } else { (this.2, other) };
            return self.end(Term::Branch { cond, then, els });
        }
        // A few numbers among others that all lead to the same place are asked for one by one.
        let mut all: Vec<u32> = cases.iter().map(|c| c.2.0).collect();
        all.sort_unstable();
        let most = cases.iter().map(|c| c.2).max_by_key(|l| all.partition_point(|a| *a <= l.0) - all.partition_point(|a| *a < l.0)).unwrap_or(first.2);
        let some: Vec<_> = cases.iter().filter(|c| c.2 != most).collect();
        if some.len() <= 3 && some.iter().all(|c| c.0 == c.1) {
            for (i, c) in some.iter().enumerate() {
                let (a, b) = (self.take(v), number(self, c.0));
                let cond = self.emit(Inst::Cmp { op: CmpOp::Eq, ty, a, b });
                let els = if i + 1 < some.len() { self.label() } else { most };
                self.end(Term::Branch { cond, then: c.2, els });
                if i + 1 < some.len() { self.place_label(els) }
            }
            return;
        }
        // In or out, such as whether this is a letter: which part it is in does not matter, and is
        // hard to foresee for the processor, so there is one branch for all parts.
        if some.len() <= MOST_PARTS && some.iter().all(|c| c.2 == some[0].2) {
            let a = self.take(v);
            let parts: Vec<Value> = some.iter().map(|c| self.is_between(ty, a, c.0, c.1)).collect();
            let cond = parts.into_iter().reduce(|a, b| self.plain(BinOp::Or, Ty::Bool, a, b)).unwrap_or(a);
            return self.end(Term::Branch { cond, then: some[0].2, els: most });
        }
        let half = cases.len() / 2;
        let (low, high) = (self.label(), self.label());
        let (a, b) = (self.take(v), number(self, cases[half].0));
        let cond = self.emit(Inst::Cmp { op: CmpOp::Lt, ty, a, b });
        self.end(Term::Branch { cond, then: low, els: high });
        self.place_label(low);
        self.halves(v, ty, &cases[..half]);
        self.place_label(high);
        self.halves(v, ty, &cases[half..]);
    }

    pub(super) fn is_between(&mut self, ty: Ty, a: Value, from: i128, to: i128) -> Value {
        let first = self.constant(ty, from as u64);
        if from == to { return self.emit(Inst::Cmp { op: CmpOp::Eq, ty, a, b: first }) }
        // One test for both ends: below the first, the difference is a large number.
        let a = self.plain(BinOp::Sub, ty, a, first);
        let same = match ty { Ty::I8 => Ty::U8, Ty::I16 => Ty::U16, Ty::I32 => Ty::U32, Ty::I64 => Ty::U64, _ => ty };
        let a = if same == ty { a } else { self.emit(Inst::Cast { from: ty, to: same, a }) };
        let b = self.constant(same, (to - from) as u64);
        self.emit(Inst::Cmp { op: CmpOp::Le, ty: same, a, b })
    }

    // -------------------------------------------- Where patterns stand

    pub(super) fn match_expr(&mut self, id: u32, n: Node, to: To) -> Value {
        let used = self.spread(id, to);
        self.choose_between(n, Goal::To(used));
        self.gather(to, used)
    }
    /// A `match`. With a value, it ends where that is there; as a condition it ends the block.
    pub(super) fn choose_between(&mut self, n: Node, goal: Goal) {
        let word = |l: &Self, arm: u32, k: u32| l.p.extra[(n.b + 3 * arm + k) as usize];
        let arms: Vec<(u32, u32)> = (0..n.c).map(|i| (word(self, i, 0), word(self, i, 1))).collect();
        // As a condition, it ends all that is in it.
        let (before, floor) = if let Goal::To(_) = goal { (self.drops.len(), self.floor) } else { self.scope() };
        let m = self.prepare(n.a, &arms);
        // References to what is left of the value may be in the result.
        let base = self.drops.len();
        let join = self.label();
        self.choose(&m, |l, arm, _| {
            let body = word(l, arm, 2);
            match goal {
                Goal::To(to) => { l.whole(body, to); l.unwind(base); l.jump(join) }
                Goal::Fork(yes, no, all) => {
                    if l.drops.len() == before { l.condition(body, yes, no, all) } else {
                        // Its value alone goes on.
                        let (fits, not) = (l.label(), l.label());
                        l.condition(body, fits, not, l.drops.len());
                        l.on_the_way(fits, before, yes);
                        l.on_the_way(not, all, no);
                    }
                    l.drops.truncate(base);
                }
            }
        });
        match goal { Goal::To(_) => self.place_label(join), Goal::Fork(..) => self.drops.truncate(before) }
        self.floor = floor;
    }
    /// `let p = x` as a condition.
    pub(super) fn fits(&mut self, n: Node, yes: Label, no: Label, all: usize) {
        let m = self.prepare(n.b, &[(n.a, NONE), (NONE, NONE)]);
        let base = self.drops.len();
        let mut kept = vec![];
        self.choose(&m, |l, arm, _| {
            if arm == 0 { kept = l.drops.split_off(base); l.jump(yes) } else { l.leave(all, no); l.drops.truncate(base) }
        });
        self.drops.append(&mut kept);
    }
    /// `let p = x;`, a statement before which `drops` had this length.
    pub(super) fn unpack(&mut self, n: Node, temps: usize) {
        let mut arms = vec![(self.p.extra[n.a as usize], NONE)];
        if n.c != NONE { arms.push((NONE, NONE)) }
        let m = self.prepare(n.b, &arms);
        let base = self.drops.len();
        let (fits, mut names) = (self.label(), vec![]);
        // Without an `else`, the other variants can have no value.
        let tested = n.c != NONE || m.rows.iter().any(|r| !r.tests.is_empty());
        let mut rest = vec![];
        self.choose(&m, |l, arm, left| {
            if arm == 1 {
                // The temporary values are gone before the `else`.
                let rest = l.free_from(temps);
                l.expr(n.c, To::Nowhere);
                if !l.dead { l.end(Term::Unreachable) }
                l.drops.truncate(temps);
                l.drops.extend(rest);
                return l.drops.truncate(base);
            }
            names = l.drops.split_off(base + left);
            rest = l.drops.split_off(base);
            if tested { l.jump(fits) }
        });
        if tested { self.place_label(fits) }
        for o in &mut rest { o.lasts = n.flags & HELD != 0 }
        self.drops.append(&mut rest);
        if n.flags & HELD != 0 && m.loud { self.drops[base - 1].lasts = true }
        self.declared(temps, names);
    }

    /// Collect function-wide array cuts from every pattern in `body` before lowering,
    /// matching rustc's per-function `MoveData`. Only called when `self.c.splits` is set.
    #[cold]
    #[inline(never)]
    pub(super) fn collect_cuts(&mut self, body: u32) {
        self.scan_cuts(body, &mut vec![]);
    }
    /// A shadowed arm contributes neither its bindings nor moves in its guard or body.
    /// For `|`, a binding outside the alternatives can occur in several rows. Keep
    /// it if any of those rows fits, even when another row was shadowed.
    /// Says whether it can be that none of them fits.
    fn mark_unreachable(&mut self, of: u32, arms: &[(u32, u32)]) -> bool {
        let m = self.pattern_rows::<true>(of, arms);
        if m.rows.len() <= 1 { return m.rows.iter().all(|r| !r.tests.is_empty()) }
        let mut live = vec![false; m.rows.len()];
        let mut none = false;
        for step in self.plan(&m).0 {
            match step { Step::Fits(i, _) => live[i as usize] = true, Step::Never => none = true, _ => {} }
        }
        if live.iter().all(|&v| v) { return none }
        let dead = &mut self.cuts.get_or_insert_default().unreachable;
        for (row, &fits) in m.rows.iter().zip(&live) {
            if !fits {
                dead.insert(arms[row.arm as usize].0);
                dead.extend(row.names.iter().map(|n| n.0));
            }
        }
        for (row, &fits) in m.rows.iter().zip(&live) {
            if fits {
                dead.remove(&arms[row.arm as usize].0);
                for n in &row.names { dead.remove(&n.0); }
            }
        }
        none
    }
    fn shadowed(&self, pat: u32) -> bool {
        self.cuts.as_ref().is_some_and(|c| c.unreachable.contains(&pat))
    }
    /// Looks at what runs, and says whether anything can come after it: rustc has thrown away what does not run before it decides
    /// what goes away where. `ends`: for each block and loop around it, whether something leaves it.
    fn scan_cuts(&mut self, id: u32, ends: &mut Vec<bool>) -> bool {
        if id == NONE { return true }
        let n = self.p.nodes[id as usize];
        let on = match n.kind {
            K::Err | K::Done | K::Unit | K::Lit | K::Float | K::Bool | K::Char | K::Str
            | K::Const | K::Table | K::Number | K::Path | K::Long | K::Nothing | K::Closure => true,
            K::Continue | K::Panic => false,
            K::Not | K::Neg | K::Cast | K::Point | K::Object | K::Field | K::Deref | K::Ref | K::Try | K::Make => self.scan_cuts(n.a, ends),
            K::Return | K::Exit => { self.scan_cuts(n.a, ends); false }
            K::Break => {
                if self.scan_cuts(n.a, ends) { let i = ends.len().checked_sub(n.b as usize + 1); if let Some(e) = i.and_then(|i| ends.get_mut(i)) { *e = true } }
                false
            }
            K::Bin | K::Same | K::Concat | K::AssignOp | K::Index | K::Repeat | K::Range => self.scan_cuts(n.a, ends) && self.scan_cuts(n.b, ends),
            K::Assign => self.scan_cuts(n.b, ends) && self.scan_cuts(n.a, ends),
            K::And | K::Or => { let (yes, no) = self.scan_condition(id, ends); yes || no }
            K::Part => [n.a, n.b, n.c].into_iter().all(|i| self.scan_cuts(i, ends)),
            K::If => {
                let (yes, no) = self.scan_condition(n.a, ends);
                let yes = yes && self.scan_cuts(n.b, ends);
                no && self.scan_cuts(n.c, ends) || yes
            }
            K::Let => self.scan_cuts(n.b, ends),
            K::Assert => { let (yes, no) = self.scan_condition(n.a, ends); if no { self.scan_cuts(n.b, ends); } yes }
            K::AssertCmp => { let on = self.scan_cuts(n.a, ends) && self.scan_cuts(n.b, ends); if on { self.scan_cuts(n.c, ends); } on }
            K::Call | K::Raw => self.scan_list(n.b, n.c, ends),
            K::Method | K::Invoke => self.scan_cuts(n.a, ends) && self.scan_list(n.b, n.c, ends),
            K::Array | K::Tuple | K::Variant => self.scan_list(n.a, n.b, ends),
            K::Print => self.scan_list(n.a, n.b, ends) && n.op != print::PANIC,
            K::Block => self.scan_list(n.a, n.b, ends) && self.scan_cuts(n.c, ends),
            K::Struct => {
                let first = n.a as usize + NAME;
                (0..n.b as usize).all(|i| self.scan_cuts(self.p.extra[first + i * 4 + 3], ends)) && (n.op & REST == 0 || self.scan_cuts(self.p.extra[first + n.b as usize * 4], ends))
            }
            K::Loop => {
                ends.push(false);
                let on = self.scan_cuts(n.a, ends);
                ends.pop() == Some(true) || on && n.op == BLOCK
            }
            K::While => {
                ends.push(false);
                let (yes, no) = self.scan_condition(n.a, ends);
                if yes { self.scan_cuts(n.b, ends); }
                ends.pop() == Some(true) || no
            }
            K::For => {
                let last = self.p.extra[n.a as usize + 3];
                let on = if n.op == range::OTHER { let h = self.c.heads[last as usize]; self.scan_cuts(h.of, ends) && self.scan_cuts(h.step, ends) } else { self.scan_cuts(n.b, ends) && self.scan_cuts(last, ends) };
                if on {
                    ends.push(false);
                    self.scan_cuts(n.c, ends);
                    ends.pop();
                }
                on
            }
            K::Bind => {
                let pat = self.p.extra[n.a as usize];
                self.scan_cuts(n.b, ends) && {
                    let other = self.mark_unreachable(n.b, &[(pat, NONE)]);
                    self.record_pat_cut(n.b, pat);
                    if other { self.scan_cuts(n.c, ends); }
                    true
                }
            }
            K::Is => self.scan_condition(id, ends).0,
            K::Match => self.scan_cuts(n.a, ends) && {
                let arms: Vec<_> = (0..n.c).map(|i| {
                    let j = (n.b + 3 * i) as usize;
                    (self.p.extra[j], self.p.extra[j + 1])
                }).collect();
                self.mark_unreachable(n.a, &arms);
                let mut on = false;
                for i in 0..n.c {
                    let [pat, guard, body] = [0, 1, 2].map(|k| self.p.extra[(n.b + 3 * i + k) as usize]);
                    if self.shadowed(pat) { continue }
                    let fits = guard == NONE || self.scan_condition(guard, ends).0;
                    // rustc takes the values for the arm only after its condition.
                    if fits { self.record_pat_cut(n.a, pat) }
                    on |= fits && self.scan_cuts(body, ends);
                }
                on
            },
        };
        on && !(matches!(n.kind, K::Call | K::Method | K::Invoke) && self.gives_nothing(id))
    }
    fn scan_list(&mut self, from: u32, count: u32, ends: &mut Vec<bool>) -> bool { (from..from + count).all(|i| self.scan_cuts(self.p.extra[i as usize], ends)) }
    /// A call for a value of a type that has none does not come back.
    fn gives_nothing(&self, id: u32) -> bool {
        let t = self.c.vars.find(self.c.tys[id as usize]);
        t == NEVER || self.tt.as_struct(self.c.vars.settle(t)).is_some_and(|s| crate::is_std(s.sym) && self.tt.sigs.name(s.sym) == "Infallible")
    }
    /// The same for a condition: can it be true, and can it be false?
    fn scan_condition(&mut self, id: u32, ends: &mut Vec<bool>) -> (bool, bool) {
        let n = self.p.nodes[id as usize];
        match n.kind {
            K::And => {
                let (yes, no) = self.scan_condition(n.a, ends);
                let (both, not) = if yes { self.scan_condition(n.b, ends) } else { (false, false) };
                (both, no || not)
            }
            K::Or => {
                let (yes, no) = self.scan_condition(n.a, ends);
                let (other, not) = if no { self.scan_condition(n.b, ends) } else { (false, false) };
                (yes || other, not)
            }
            K::Not => { let (yes, no) = self.scan_condition(n.a, ends); (no, yes) }
            K::Is => {
                if !self.scan_cuts(n.b, ends) { return (false, false) }
                let other = self.mark_unreachable(n.b, &[(n.a, NONE)]);
                self.record_pat_cut(n.b, n.a);
                (true, other)
            }
            _ => { let on = self.scan_cuts(id, ends); (on, on) }
        }
    }
    fn record_pat_cut(&mut self, of: u32, pat: u32) {
        let Some((decl, steps)) = self.root_steps(of) else { return };
        let t = self.c.ty(of);
        if !self.tt.is_loud(&self.c.vars, t) { return }
        let Some(cut) = self.pat_cut(pat, t, false) else { return };
        let cut = wrap_steps(cut, &steps);
        self.add_whole_cut(decl, cut);
    }
    fn pat_cut(&mut self, id: u32, t: Tv, in_array: bool) -> Option<Cut> {
        let p = self.p.pats[id as usize];
        let t = self.c.vars.settle(t);
        if self.c.pats[id as usize].refs > 0 || self.shadowed(id) { return None }
        match p.kind {
            P::Err | P::Wild | P::Rest | P::Path | P::Value | P::Range | P::Ref => None,
            P::Bind => {
                let sub = self.p.extra[p.a as usize + 3];
                let sub_cut = if sub != NONE { self.pat_cut(sub, t, in_array) } else { None };
                let by_ref = p.flags & (BY_REFERENCE | IMPLICIT) != 0;
                if !by_ref && in_array && self.tt.owns(&self.c.vars, t) {
                    Some(sub_cut.unwrap_or(Cut::All))
                } else {
                    sub_cut
                }
            }
            P::Or => {
                let mut acc = None;
                for i in 0..p.b {
                    let q = self.p.extra[(p.a + i) as usize];
                    if let Some(c) = self.pat_cut(q, t, in_array) {
                        acc = Some(match acc { Some(a) => merge_cut(a, c), None => c });
                    }
                }
                acc
            }
            P::List => {
                let Some(d) = self.tt.get(t).filter(|d| d.kind == Kind::Array) else { return None };
                let elem = self.c.vars.settle(d.elem);
                let mut slots = vec![None; d.len as usize];
                let mut any = false;
                for (part, q) in children(self.p, self.tt, &p, t) {
                    if part >= SPAN {
                        let (from, to) = ends(part);
                        let sub_t = self.tt.def(Kind::Array, elem, (to - from) as u64);
                        if self.pat_cut(q, sub_t, true).is_some() {
                            for i in from..to {
                                if let Some(s) = slots.get_mut(i as usize) { *s = Some(Cut::All); any = true }
                            }
                        }
                    } else if (part as usize) < slots.len() {
                        if let Some(c) = self.pat_cut(q, elem, true) {
                            slots[part as usize] = Some(match slots[part as usize].take() {
                                Some(old) => merge_cut(old, c),
                                None => c,
                            });
                            any = true;
                        }
                    }
                }
                any.then_some(Cut::Array(slots))
            }
            P::Tuple | P::Variant | P::Struct => {
                let mut fields: Vec<(u32, Cut)> = vec![];
                let mut any = false;
                for (part, q) in children(self.p, self.tt, &p, t) {
                    let ft = self.field(Place::Zero, t, part).1;
                    if let Some(c) = self.pat_cut(q, ft, in_array) {
                        any = true;
                        if !matches!(c, Cut::All | Cut::Ways(..)) { insert_field(&mut fields, part, c) }
                    }
                }
                if !any { return None }
                let shape = self.shape(t);
                if fields.is_empty() {
                    if shape.tag != Ty::Unit && p.c != NONE {
                        return Some(Cut::Ways(p.c, p.c));
                    }
                    return Some(Cut::All);
                }
                if shape.tag != Ty::Unit && p.c != NONE {
                    Some(Cut::Enum(p.c, p.c, vec![(p.c, fields)]))
                } else {
                    Some(Cut::Fields(fields))
                }
            }
        }
    }
    /// Walk `id` up through field projections and `Box` dereferences to its root declaration.
    /// Steps are returned from root down to `id`. Returns `None` if behind a reference or temporary.
    pub(super) fn root_steps(&self, mut cur: u32) -> Option<(u32, Vec<Up>)> {
        let mut steps = vec![];
        loop {
            let n = self.p.nodes[cur as usize];
            match n.kind {
                K::Path => {
                    if self.tt.is_ref(self.c.ty(cur)) { return None }
                    steps.reverse();
                    return Some((n.c, steps));
                }
                K::Field => {
                    if self.tt.is_ref(self.c.ty(n.a)) { return None }
                    let t = self.ty(n.a);
                    if n.b == BOXED && self.tt.boxed(t).is_some() {
                        steps.push(Up::Boxed);
                    } else {
                        steps.push(Up::Field(n.b));
                    }
                    cur = n.a;
                }
                K::Deref => {
                    if self.tt.boxed(self.c.ty(n.a)).is_some() {
                        steps.push(Up::Boxed);
                        cur = n.a;
                    } else {
                        return None;
                    }
                }
                _ => return None,
            }
        }
    }
    /// Union of cuts across reachable rows of `m`, for temporary scrutinees (`m.loud` or temp `Box`).
    #[cold]
    #[inline(never)]
    fn choice_all_cut(&self, m: &Choice, steps: &[Step]) -> Option<Rc<Cut>> {
        let mut cut = None;
        for step in steps {
            let Step::Fits(i, _) = step else { continue };
            let row = &m.rows[*i as usize];
            for &(_, spot, by_ref) in &row.names {
                if !by_ref && self.tt.owns(&self.c.vars, m.spots[spot as usize].ty) {
                    self.add_spot(m, spot, &mut cut);
                }
            }
        }
        cut.map(Rc::new)
    }

    /// The names of a row have taken parts of an array: rustc frees what is left of it in pieces between
    /// these, the last first, each from its beginning on.
    #[cold]
    #[inline(never)]
    fn split_choice(&mut self, m: &Choice, row: &Row, temp_all: Option<&Rc<Cut>>) {
        let mut cut = None;
        for &(_, spot, by_ref) in &row.names {
            if !by_ref && self.tt.owns(&self.c.vars, m.spots[spot as usize].ty) { self.add_spot(m, spot, &mut cut) }
        }
        let Some((p, t, cut, all)) = cut.and_then(|cut| self.cut_whole(m, cut, temp_all)) else { return };
        self.set_cut(p, t, cut, all);
    }
    /// On the way to `to` the variant at a spot is one of `ways`. In rustc's `MaybeUninitialized`
    /// dataflow (`apply_switch_int_edge_effect`), moves inside OTHER variants count as uninitialized
    /// on this edge, so arrays in or around the enum go away in pieces.
    #[cold]
    #[inline(never)]
    fn split_others(&mut self, m: &Choice, spot: u32, ways: (i128, i128), to: Label, temp_all: Option<&Rc<Cut>>) {
        let mut spot_steps = vec![];
        let mut cur = spot;
        while cur != 0 {
            let s = &m.spots[cur as usize];
            if s.part == BEHIND || s.part == LENGTH { return }
            spot_steps.push((s.up, s.part));
            cur = s.up;
        }
        spot_steps.reverse();
        let Some((root_p, root_ty, root_steps, all_cut)) = self.root_all_cut(m, temp_all) else { return };
        let Some((in_array, spot_all)) = self.sub_cut_at(m, &all_cut, &root_steps, &spot_steps) else { return };
        let dyn_leaf = if in_array {
            match spot_all {
                Cut::Enum(lo, hi, all_ways) if (*lo as i128) < ways.0 || (*hi as i128) > ways.1 => {
                    let other: Vec<_> = all_ways.iter().filter(|(w, _)| (*w as i128) < ways.0 || (*w as i128) > ways.1).cloned().collect();
                    if other.is_empty() { Cut::All } else { Cut::Enum(other.first().unwrap().0, other.last().unwrap().0, other) }
                }
                Cut::Ways(lo, hi) if (*lo as i128) < ways.0 || (*hi as i128) > ways.1 => Cut::All,
                _ => return,
            }
        } else {
            let Cut::Enum(_, _, all_ways) = spot_all else { return };
            let other: Vec<_> = all_ways.iter().filter(|(w, _)| (*w as i128) < ways.0 || (*w as i128) > ways.1).cloned().collect();
            if other.is_empty() { return }
            let (lo, hi) = (other.first().unwrap().0, other.last().unwrap().0);
            Cut::Enum(lo, hi, other)
        };
        let dyn_cut = self.cut_from_steps_with(m, &spot_steps, false, dyn_leaf);
        let dyn_cut = wrap_steps(dyn_cut, &root_steps);
        self.carry_cut(to, root_p, root_ty, dyn_cut, all_cut);
    }
    /// For a temporary place expression like `**Box::new(Box::new([..]))`, return `(outer_temp_expr, steps)`.
    fn temp_owner_steps(&self, mut cur: u32) -> Option<(u32, Vec<Up>)> {
        let mut steps = vec![];
        loop {
            let n = self.p.nodes[cur as usize];
            match n.kind {
                K::Field if !self.tt.is_ref(self.c.ty(n.a)) => {
                    let t = self.ty(n.a);
                    steps.push(if n.b == BOXED && self.tt.boxed(t).is_some() { Up::Boxed } else { Up::Field(n.b) });
                    cur = n.a;
                }
                K::Deref if self.tt.boxed(self.c.ty(n.a)).is_some() => {
                    steps.push(Up::Boxed);
                    cur = n.a;
                }
                _ => {
                    if steps.is_empty() || !self.tt.owns(&self.c.vars, self.c.ty(cur)) { return None }
                    steps.reverse();
                    return Some((cur, steps));
                }
            }
        }
    }
    /// Record a whole move through a `Box` dereference (`*v`, `**v`, `(*v).field`) on a variable with a function-wide cut.
    #[cold]
    #[inline(never)]
    pub(super) fn cut_moved(&mut self, id: u32) {
        let Some((decl, steps)) = self.root_steps(id) else { return };
        if !steps.iter().any(|s| matches!(s, Up::Boxed)) { return }
        let Some(all) = self.whole_cut(decl) else { return };
        let root_ty = self.c.vars.settle(self.c.decls[decl as usize].ty);
        let root_p = self.own_place(self.homes[decl as usize], root_ty);
        let cut = wrap_steps(Cut::All, &steps);
        self.set_cut(root_p, root_ty, cut, all);
    }
    /// Propagate loop back-edge cuts of outer variables to the loop header before lowering the body (bx04).
    /// Runs only when `self.cuts` is active and at least one live outer variable has a function-wide cut.
    #[cold]
    #[inline(never)]
    pub(super) fn loop_header_cuts(&mut self, body: u32, cond: Option<u32>) {
        if self.cuts.is_none() || self.dead { return }
        let mut outer: Vec<(u32, Place, Tv, Rc<Cut>)> = vec![];
        if let Some(cuts) = &self.cuts {
            for (d, slot) in cuts.whole.iter().enumerate() {
                let Some(all) = slot else { continue };
                let home = self.homes.get(d).copied().unwrap_or(Place::Zero);
                if home == Place::Zero { continue }
                let t = self.c.vars.settle(self.c.decls[d].ty);
                let p = self.own_place(home, t);
                if self.has_owned(p, t) { outer.push((d as u32, p, t, Rc::clone(all))) }
            }
        }
        if outer.is_empty() { return }
        let mut head: Vec<Option<Cut>> = vec![None; outer.len()];
        if let Some(cuts) = &self.cuts {
            for (i, &(_, p, t, _)) in outer.iter().enumerate() {
                if let Some(piece) = cuts.now.iter().rfind(|c| c.at == p && (c.ty == t || self.tt.same(c.ty, t))) {
                    head[i] = Some(piece.cut.clone());
                }
            }
        }
        let mut breaks: Vec<Vec<Option<Cut>>> = vec![];
        for _ in 0..8 {
            let mut state = head.clone();
            let mut back = vec![None; outer.len()];
            let ok = match cond {
                Some(c) => {
                    let mut then_s = state.clone();
                    let mut else_s = state;
                    self.sim_cond(c, &outer, &mut then_s, &mut else_s, &mut back, &mut breaks, 0);
                    state = then_s;
                    true
                }
                None => true,
            };
            if ok && self.sim_expr(body, &outer, &mut state, &mut back, &mut breaks, 0) {
                join_loop_state(&mut back, &state);
            }
            if !join_loop_state(&mut head, &back) { break }
        }
        for (i, cut) in head.into_iter().enumerate() {
            if let Some(c) = cut {
                let (_, p, t, all) = &outer[i];
                self.set_cut(*p, *t, c, Rc::clone(all));
            }
        }
    }
    fn pat_move_cut(&mut self, id: u32, t: Tv) -> Option<Cut> {
        let p = self.p.pats[id as usize];
        let t = self.c.vars.settle(t);
        if self.c.pats[id as usize].refs > 0 || self.shadowed(id) { return None }
        match p.kind {
            P::Err | P::Wild | P::Rest | P::Path | P::Value | P::Range | P::Ref => None,
            P::Bind => {
                let sub = self.p.extra[p.a as usize + 3];
                let sub_cut = if sub != NONE { self.pat_move_cut(sub, t) } else { None };
                let by_ref = p.flags & (BY_REFERENCE | IMPLICIT) != 0;
                if !by_ref && self.tt.owns(&self.c.vars, t) { Some(sub_cut.unwrap_or(Cut::All)) } else { sub_cut }
            }
            P::Or => {
                let mut acc = None;
                for i in 0..p.b {
                    if let Some(c) = self.pat_move_cut(self.p.extra[(p.a + i) as usize], t) {
                        acc = Some(match acc { Some(a) => merge_cut(a, c), None => c });
                    }
                }
                acc
            }
            P::List => {
                let Some(d) = self.tt.get(t).filter(|d| d.kind == Kind::Array) else { return None };
                let elem = self.c.vars.settle(d.elem);
                let mut slots = vec![None; d.len as usize];
                let mut any = false;
                for (part, q) in children(self.p, self.tt, &p, t) {
                    if part >= SPAN {
                        let (from, to) = ends(part);
                        let sub_t = self.tt.def(Kind::Array, elem, (to - from) as u64);
                        if self.pat_move_cut(q, sub_t).is_some() {
                            for i in from..to { if let Some(s) = slots.get_mut(i as usize) { *s = Some(Cut::All); any = true } }
                        }
                    } else if (part as usize) < slots.len()
                        && let Some(c) = self.pat_move_cut(q, elem)
                    {
                        slots[part as usize] = Some(match slots[part as usize].take() { Some(old) => merge_cut(old, c), None => c });
                        any = true;
                    }
                }
                any.then_some(Cut::Array(slots))
            }
            P::Tuple | P::Variant | P::Struct => {
                let mut fields = vec![];
                for (part, q) in children(self.p, self.tt, &p, t) {
                    let ft = self.field(Place::Zero, t, part).1;
                    if let Some(c) = self.pat_move_cut(q, ft) { insert_field(&mut fields, part, c) }
                }
                if fields.is_empty() { return None }
                let shape = self.shape(t);
                if shape.tag != Ty::Unit && p.c != NONE { Some(Cut::Enum(p.c, p.c, vec![(p.c, fields)])) } else { Some(Cut::Fields(fields)) }
            }
        }
    }
    fn sim_apply_pat(&mut self, pat: u32, expr: u32, outer: &[(u32, Place, Tv, Rc<Cut>)], state: &mut [Option<Cut>]) {
        let Some((decl, steps)) = self.root_steps(expr) else { return };
        let Some(oi) = outer.iter().position(|o| o.0 == decl) else { return };
        let Some(cut) = self.pat_move_cut(pat, self.c.ty(expr)) else { return };
        let wrapped = wrap_steps(cut, &steps);
        match &mut state[oi] {
            Some(old) => merge_cut_into(old, wrapped),
            slot => *slot = Some(wrapped),
        }
    }
    fn sim_switch_other(&self, pat: u32, expr: u32, outer: &[(u32, Place, Tv, Rc<Cut>)], state: &mut [Option<Cut>], on_else: bool) {
        let Some((decl, steps)) = self.root_steps(expr) else { return };
        let Some(oi) = outer.iter().position(|o| o.0 == decl) else { return };
        let mut cur: &Cut = &outer[oi].3;
        for &step in &steps {
            cur = match (cur, step) {
                (Cut::Fields(list), Up::Field(f)) => match list.binary_search_by_key(&f, |&(ef, _)| ef) { Ok(i) => &list[i].1, Err(_) => return },
                (Cut::Box(sub), Up::Boxed) => sub,
                _ => return,
            };
        }
        let Cut::Enum(_, _, all_ways) = cur else { return };
        let p = self.p.pats[pat as usize];
        let way = if matches!(p.kind, P::Variant | P::Struct) && p.c != NONE { Some(p.c) } else { None };
        let other: Vec<_> = match (way, on_else) {
            (Some(w), true) => all_ways.iter().filter(|(ew, _)| *ew == w).cloned().collect(),
            (Some(w), false) => all_ways.iter().filter(|(ew, _)| *ew != w).cloned().collect(),
            (None, false) => all_ways.clone(),
            (None, true) => return,
        };
        if other.is_empty() { return }
        let (lo, hi) = (other.first().unwrap().0, other.last().unwrap().0);
        let wrapped = wrap_steps(Cut::Enum(lo, hi, other), &steps);
        match &mut state[oi] {
            Some(old) => merge_cut_into(old, wrapped),
            slot => *slot = Some(wrapped),
        }
    }
    fn sim_cond(&mut self, id: u32, outer: &[(u32, Place, Tv, Rc<Cut>)], then_s: &mut Vec<Option<Cut>>, else_s: &mut Vec<Option<Cut>>, back: &mut Vec<Option<Cut>>, breaks: &mut Vec<Vec<Option<Cut>>>, depth: u32) -> (bool, bool) {
        let n = self.p.nodes[id as usize];
        match n.kind {
            K::Is => {
                if self.root_steps(n.b).is_none_or(|(d, _)| !outer.iter().any(|o| o.0 == d))
                    && !self.sim_expr(n.b, outer, then_s, back, breaks, depth)
                {
                    return (false, false);
                }
                *else_s = then_s.clone();
                self.sim_apply_pat(n.a, n.b, outer, then_s);
                (true, true)
            }
            K::And => {
                let mut mid = then_s.clone();
                let mut e1 = then_s.clone();
                let (t1, f1) = self.sim_cond(n.a, outer, &mut mid, &mut e1, back, breaks, depth);
                if !t1 { *else_s = e1; return (false, f1) }
                let mut e2 = mid.clone();
                let (t2, f2) = self.sim_cond(n.b, outer, &mut mid, &mut e2, back, breaks, depth);
                *then_s = mid;
                *else_s = match (f1, f2) {
                    (true, true) => { join_loop_state(&mut e1, &e2); e1 }
                    (true, false) => e1,
                    (false, true) => e2,
                    (false, false) => vec![None; outer.len()],
                };
                (t2, f1 || f2)
            }
            _ => {
                let ok = self.sim_expr(id, outer, then_s, back, breaks, depth);
                *else_s = then_s.clone();
                (ok, ok)
            }
        }
    }
    fn sim_expr(&mut self, id: u32, outer: &[(u32, Place, Tv, Rc<Cut>)], state: &mut Vec<Option<Cut>>, back: &mut Vec<Option<Cut>>, breaks: &mut Vec<Vec<Option<Cut>>>, depth: u32) -> bool {
        if id == NONE { return true }
        let n = self.p.nodes[id as usize];
        match n.kind {
            K::Err | K::Unit | K::Lit | K::Bool | K::Char | K::Float | K::Const | K::Number | K::Str | K::Nothing | K::Closure | K::Done | K::Long | K::Table => true,
            K::Return => {
                if n.a != NONE { self.sim_expr(n.a, outer, state, back, breaks, depth); }
                false
            }
            K::Continue => {
                if n.b as u32 == depth { join_loop_state(back, state); }
                false
            }
            K::Break => {
                if n.a != NONE && !self.sim_expr(n.a, outer, state, back, breaks, depth) { return false }
                let idx = n.b as usize;
                if idx < breaks.len() {
                    let at = breaks.len() - 1 - idx;
                    join_loop_state(&mut breaks[at], state);
                }
                false
            }
            K::Block => {
                for i in 0..n.b {
                    let s = self.p.extra[(n.a + i) as usize];
                    if !self.sim_expr(s, outer, state, back, breaks, depth) { return false }
                }
                if n.c != NONE && !self.sim_expr(n.c, outer, state, back, breaks, depth) { return false }
                true
            }
            K::Let => self.sim_expr(n.b, outer, state, back, breaks, depth),
            K::Bind => {
                let pat = self.p.extra[n.a as usize];
                let is_outer = self.root_steps(n.b).is_some_and(|(d, _)| outer.iter().any(|o| o.0 == d));
                if !is_outer && !self.sim_expr(n.b, outer, state, back, breaks, depth) { return false }
                if n.c != NONE {
                    let mut els = state.clone();
                    if is_outer { self.sim_switch_other(pat, n.b, outer, &mut els, true) }
                    self.sim_expr(n.c, outer, &mut els, back, breaks, depth);
                }
                if is_outer { self.sim_apply_pat(pat, n.b, outer, state) }
                true
            }
            K::Assign => {
                if !self.sim_expr(n.b, outer, state, back, breaks, depth) { return false }
                if let Some((decl, steps)) = self.root_steps(n.a)
                    && let Some(oi) = outer.iter().position(|o| o.0 == decl)
                {
                    if steps.is_empty() {
                        state[oi] = None;
                    } else if let Some(cur) = &mut state[oi] {
                        own::take_cut_steps(cur, &outer[oi].3, &steps);
                        if cur.is_empty() { state[oi] = None }
                    }
                } else {
                    self.sim_place_sub(n.a, outer, state, back, breaks, depth);
                }
                true
            }
            K::If => {
                let mut then_s = state.clone();
                let mut else_s = state.clone();
                let (t_ok, e_ok) = self.sim_cond(n.a, outer, &mut then_s, &mut else_s, back, breaks, depth);
                let t_live = t_ok && self.sim_expr(n.b, outer, &mut then_s, back, breaks, depth);
                let e_live = e_ok && (n.c == NONE || self.sim_expr(n.c, outer, &mut else_s, back, breaks, depth));
                match (t_live, e_live) {
                    (true, true) => { join_loop_state(&mut then_s, &else_s); *state = then_s; true }
                    (true, false) => { *state = then_s; true }
                    (false, true) => { *state = else_s; true }
                    (false, false) => false,
                }
            }
            K::Match => {
                let is_outer = self.root_steps(n.a).is_some_and(|(d, _)| outer.iter().any(|o| o.0 == d));
                if !is_outer && !self.sim_expr(n.a, outer, state, back, breaks, depth) { return false }
                let any_way = is_outer && (0..n.c).any(|i| {
                    let pat = self.p.extra[(n.b + 3 * i) as usize];
                    let p = self.p.pats[pat as usize];
                    !self.shadowed(pat) && matches!(p.kind, P::Variant | P::Struct) && p.c != NONE
                });
                let mut out = vec![None; outer.len()];
                let mut any = false;
                for i in 0..n.c {
                    let [pat, guard, arm] = [0, 1, 2].map(|k| self.p.extra[(n.b + 3 * i + k) as usize]);
                    if self.shadowed(pat) { continue }
                    let mut arm_s = state.clone();
                    if any_way { self.sim_switch_other(pat, n.a, outer, &mut arm_s, false) }
                    if guard != NONE && !self.sim_expr(guard, outer, &mut arm_s, back, breaks, depth) { continue }
                    if is_outer { self.sim_apply_pat(pat, n.a, outer, &mut arm_s) }
                    if self.sim_expr(arm, outer, &mut arm_s, back, breaks, depth) {
                        if !any { out = arm_s; any = true } else { join_loop_state(&mut out, &arm_s); }
                    }
                }
                if any { *state = out; true } else { false }
            }
            K::Loop => {
                breaks.push(vec![None; outer.len()]);
                let mut body_s = state.clone();
                let fell = self.sim_expr(n.a, outer, &mut body_s, back, breaks, depth + 1);
                let brk = breaks.pop().unwrap();
                if n.op == BLOCK {
                    if fell { join_loop_state(&mut body_s, &brk); *state = body_s; true } else { *state = brk; true }
                } else {
                    *state = brk;
                    true
                }
            }
            K::While => {
                breaks.push(vec![None; outer.len()]);
                let mut then_s = state.clone();
                let mut else_s = state.clone();
                let (t_ok, _) = self.sim_cond(n.a, outer, &mut then_s, &mut else_s, back, breaks, depth + 1);
                if t_ok { self.sim_expr(n.b, outer, &mut then_s, back, breaks, depth + 1); }
                let brk = breaks.pop().unwrap();
                join_loop_state(state, &else_s);
                join_loop_state(state, &then_s);
                join_loop_state(state, &brk);
                true
            }
            K::For => {
                if !self.sim_expr(n.b, outer, state, back, breaks, depth) { return false }
                breaks.push(vec![None; outer.len()]);
                let mut body_s = state.clone();
                self.sim_expr(n.c, outer, &mut body_s, back, breaks, depth + 1);
                let brk = breaks.pop().unwrap();
                join_loop_state(state, &body_s);
                join_loop_state(state, &brk);
                true
            }
            K::Path | K::Field | K::Deref => {
                if let Some((decl, steps)) = self.root_steps(id) {
                    if let Some(oi) = outer.iter().position(|o| o.0 == decl)
                        && self.tt.owns(&self.c.vars, self.c.ty(id))
                    {
                        let wrapped = wrap_steps(Cut::All, &steps);
                        match &mut state[oi] {
                            Some(old) => merge_cut_into(old, wrapped),
                            slot => *slot = Some(wrapped),
                        }
                    }
                    true
                } else {
                    // The numbers of a path say where its name stands.
                    n.kind == K::Path || self.sim_expr(n.a, outer, state, back, breaks, depth)
                }
            }
            K::Ref => self.sim_place_sub(n.a, outer, state, back, breaks, depth),
            K::Call | K::Raw => {
                for i in 0..n.c {
                    let a = self.p.extra[(n.b + i) as usize];
                    if !self.sim_expr(a, outer, state, back, breaks, depth) { return false }
                }
                true
            }
            K::Method => {
                let takes_val = if n.op < method::BY_VALUE {
                    method::METHODS[n.op as usize].takes == method::Takes::Value
                } else {
                    n.op == method::BY_VALUE
                };
                if takes_val {
                    if !self.sim_expr(n.a, outer, state, back, breaks, depth) { return false }
                } else if !self.sim_place_sub(n.a, outer, state, back, breaks, depth) {
                    return false;
                }
                for i in 0..n.c {
                    let a = self.p.extra[(n.b + i) as usize];
                    if !self.sim_expr(a, outer, state, back, breaks, depth) { return false }
                }
                true
            }
            K::Struct => {
                let base = n.a as usize + NAME;
                for i in 0..n.b as usize {
                    if !self.sim_expr(self.p.extra[base + i * 4 + 3], outer, state, back, breaks, depth) { return false }
                }
                if let Some((rest, _)) = self.p.rest_of(n, n.b)
                    && !self.sim_expr(rest, outer, state, back, breaks, depth)
                {
                    return false;
                }
                true
            }
            K::Tuple | K::Array | K::Variant | K::Print => {
                for i in 0..n.b {
                    if !self.sim_expr(self.p.extra[(n.a + i) as usize], outer, state, back, breaks, depth) { return false }
                }
                true
            }
            K::Repeat => self.sim_expr(n.a, outer, state, back, breaks, depth) && self.sim_expr(n.b, outer, state, back, breaks, depth),
            K::Index => self.sim_place_sub(n.a, outer, state, back, breaks, depth) && self.sim_expr(n.b, outer, state, back, breaks, depth),
            K::Bin | K::Same | K::Concat | K::And | K::Or | K::AssignOp => self.sim_expr(n.a, outer, state, back, breaks, depth) && self.sim_expr(n.b, outer, state, back, breaks, depth),
            K::Cast | K::Try | K::Not | K::Neg | K::Assert | K::Make | K::Object | K::Invoke | K::Exit | K::Part => self.sim_expr(n.a, outer, state, back, breaks, depth),
            _ => true,
        }
    }
    fn sim_place_sub(&mut self, id: u32, outer: &[(u32, Place, Tv, Rc<Cut>)], state: &mut Vec<Option<Cut>>, back: &mut Vec<Option<Cut>>, breaks: &mut Vec<Vec<Option<Cut>>>, depth: u32) -> bool {
        if id == NONE || self.root_steps(id).is_some() { return true }
        let n = self.p.nodes[id as usize];
        match n.kind {
            K::Field | K::Deref => self.sim_place_sub(n.a, outer, state, back, breaks, depth),
            K::Index => self.sim_place_sub(n.a, outer, state, back, breaks, depth) && self.sim_expr(n.b, outer, state, back, breaks, depth),
            _ => self.sim_expr(id, outer, state, back, breaks, depth),
        }
    }
    /// Resolve the root value `(place, ty, steps, all_cut)` of `m`, if any pattern in the function cuts it.
    fn root_all_cut(&self, m: &Choice, temp_all: Option<&Rc<Cut>>) -> Option<(Place, Tv, Vec<Up>, Rc<Cut>)> {
        if m.loud {
            return Some((m.whole?, m.spots[0].ty, vec![], Rc::clone(temp_all?)));
        }
        if let Some((decl, steps)) = self.root_steps(m.of) {
            let all = self.whole_cut(decl)?;
            let t = self.c.vars.settle(self.c.decls[decl as usize].ty);
            let p = self.own_place(self.homes[decl as usize], t);
            return Some((p, t, steps, all));
        }
        let (p, bt, steps) = m.owner.as_ref()?;
        let all = Rc::new(wrap_steps((**temp_all?).clone(), steps));
        Some((*p, *bt, steps.clone(), all))
    }
    /// Follow `root_steps` and `spot_steps` down `all`, returning `(in_array, sub_cut)`.
    fn sub_cut_at<'c>(&self, m: &Choice, mut cur: &'c Cut, root_steps: &[Up], spot_steps: &[(u32, u32)]) -> Option<(bool, &'c Cut)> {
        let mut in_array = false;
        for &step in root_steps {
            cur = match (cur, step) {
                (Cut::Fields(list), Up::Field(f)) => &list[list.binary_search_by_key(&f, |&(ef, _)| ef).ok()?].1,
                (Cut::Box(sub), Up::Boxed) => sub,
                _ => return None,
            };
        }
        for &(up, part) in spot_steps {
            let t = m.spots[up as usize].ty;
            if self.tt.kind(t) == Some(Kind::Array) {
                in_array = true;
                let Cut::Array(slots) = cur else { return None };
                if part >= SPAN { return None }
                cur = slots.get(part as usize)?.as_ref()?;
            } else {
                let shape = self.shape(t);
                if shape.tag != Ty::Unit {
                    let w = shape.ways.iter().position(|&(first, count)| part >= first && part < first + count)? as u32;
                    let Cut::Enum(_, _, ways) = cur else { return None };
                    let wi = ways.binary_search_by_key(&w, |&(ew, _)| ew).ok()?;
                    let fi = ways[wi].1.binary_search_by_key(&part, |&(ef, _)| ef).ok()?;
                    cur = &ways[wi].1[fi].1;
                } else {
                    let Cut::Fields(list) = cur else { return None };
                    let fi = list.binary_search_by_key(&part, |&(ef, _)| ef).ok()?;
                    cur = &list[fi].1;
                }
            }
        }
        Some((in_array, cur))
    }
    /// Something is moved out of the value there, if that is in an array.
    fn add_spot(&self, m: &Choice, spot: u32, cut: &mut Option<Cut>) {
        let (mut steps, mut cur, mut in_array) = (vec![], spot, false);
        while cur != 0 {
            let s = &m.spots[cur as usize];
            if s.part == BEHIND || s.part == LENGTH { return }
            in_array |= self.tt.kind(m.spots[s.up as usize].ty) == Some(Kind::Array);
            steps.push((s.up, s.part));
            cur = s.up;
        }
        if !in_array { return }
        steps.reverse();
        let new = self.cut_from_steps_with(m, &steps, false, Cut::All);
        *cut = Some(match cut.take() { Some(mut old) => { merge_cut_into(&mut old, new); old } None => new });
    }
    /// The value in `drops` that the patterns look at or into, its dynamic cut, and its function-wide cut.
    fn cut_whole(&mut self, m: &Choice, cut: Cut, temp_all: Option<&Rc<Cut>>) -> Option<(Place, Tv, Cut, Rc<Cut>)> {
        if m.loud {
            let all = temp_all.cloned().unwrap_or_else(|| Rc::new(cut.clone()));
            return Some((m.whole?, m.spots[0].ty, cut, all));
        }
        if let Some((decl, steps)) = self.root_steps(m.of) {
            let t = self.c.vars.settle(self.c.decls[decl as usize].ty);
            let p = self.own_place(self.homes[decl as usize], t);
            let cut = wrap_steps(cut, &steps);
            let all = self.whole_cut(decl).unwrap_or_else(|| Rc::new(cut.clone()));
            return Some((p, t, cut, all));
        }
        // Dereference of a temporary `Box` (`*Box::new([..])`, `**Box::new(Box::new([..]))`, etc.).
        let (p, bt, steps) = m.owner.as_ref()?;
        let dyn_cut = wrap_steps(cut.clone(), steps);
        let all_inner = temp_all.map_or(cut, |c| (**c).clone());
        let all_cut = Rc::new(wrap_steps(all_inner, steps));
        Some((*p, *bt, dyn_cut, all_cut))
    }
    fn cut_from_steps_with(&self, m: &Choice, steps: &[(u32, u32)], in_array: bool, leaf: Cut) -> Cut {
        let Some(&(up, part)) = steps.first() else { return leaf };
        let rest = &steps[1..];
        let t = m.spots[up as usize].ty;
        if let Some(d) = self.tt.get(t).filter(|d| d.kind == Kind::Array) {
            let mut slots = vec![None; d.len as usize];
            if part >= SPAN {
                let (from, to) = ends(part);
                for i in from..to { if let Some(s) = slots.get_mut(i as usize) { *s = Some(Cut::All) } }
            } else if (part as usize) < slots.len() {
                slots[part as usize] = Some(self.cut_from_steps_with(m, rest, true, leaf));
            }
            return Cut::Array(slots);
        }
        let sub = self.cut_from_steps_with(m, rest, in_array, leaf);
        let shape = self.shape(t);
        if shape.tag != Ty::Unit
            && let Some(w) = shape.ways.iter().position(|&(first, count)| part >= first && part < first + count)
        {
            let w = w as u32;
            if in_array && matches!(sub, Cut::All | Cut::Ways(..)) { return Cut::Ways(w, w) }
            return Cut::Enum(w, w, vec![(w, vec![(part, sub)])]);
        }
        if in_array && matches!(sub, Cut::All | Cut::Ways(..)) { return Cut::All }
        Cut::Fields(vec![(part, sub)])
    }
    /// The pieces of the value at `p`, and their order.
    /// `cut` says what may have been moved on a path reaching here; `all` says what any pattern in the function cuts.
    pub(super) fn plan_of(&mut self, p: Place, t: Tv, cut: &Cut, all: &Cut) -> Plan {
        let t = self.c.vars.settle(t);
        match cut {
            Cut::All if !matches!(all, Cut::All | Cut::Ways(..)) => self.plan_of(p, t, all, all),
            Cut::All | Cut::Ways(..) => Plan::Value(p, t),
            Cut::Array(dyn_slots) => {
                let Some(d) = self.tt.get(t).filter(|d| d.kind == Kind::Array && d.len as usize == dyn_slots.len()) else { return Plan::Value(p, t) };
                let all_slots = match all {
                    Cut::Array(s) if s.len() == dyn_slots.len() => s,
                    _ => dyn_slots,
                };
                let (elem, e) = (self.c.vars.settle(d.elem), self.layout(d.elem));
                let (mut out, mut i) = (vec![], 0);
                while i < all_slots.len() {
                    let at = Self::element(p, e, i as u64);
                    if let Some(all_sub) = &all_slots[i] {
                        let sub = match &dyn_slots[i] {
                            Some(dyn_sub) => self.plan_of(at, elem, dyn_sub, all_sub),
                            None => Plan::Value(at, elem),
                        };
                        out.push(sub);
                        i += 1;
                        continue;
                    }
                    let len = all_slots[i..].iter().take_while(|s| s.is_none()).count();
                    out.push(Plan::Value(at, if len == 1 { elem } else { self.tt.def(Kind::Array, elem, len as u64) }));
                    i += len;
                }
                out.reverse();
                Plan::Array(out)
            }
            Cut::Fields(cuts) => {
                let n = self.shape(t).parts.len() as u32;
                let all_f = match all { Cut::Fields(f) => f.as_slice(), _ => &[] };
                self.plan_fields(p, t, (0, n), cuts, all_f)
            }
            Cut::Enum(_, _, ways) => {
                let shape = self.shape(t);
                let all_w = match all { Cut::Enum(_, _, w) => w.as_slice(), _ => &[] };
                Plan::Enum(p, t, ways.iter().map(|(w, cuts)| {
                    let all_f = all_w.binary_search_by_key(w, |(aw, _)| *aw).map_or(&[][..], |ai| all_w[ai].1.as_slice());
                    (*w, self.plan_fields(p, t, shape.ways[*w as usize], cuts, all_f))
                }).collect())
            }
            Cut::Box(sub) => {
                let all_sub = match all { Cut::Box(s) => s.as_ref(), _ => sub.as_ref() };
                Plan::Box(p, t, (**sub).clone(), all_sub.clone())
            }
        }
    }
    fn plan_fields(&mut self, p: Place, t: Tv, (first, count): (u32, u32), cuts: &[(u32, Cut)], all: &[(u32, Cut)]) -> Plan {
        Plan::Fields((first..first + count).map(|i| {
            let (p, t) = self.field(p, t, i);
            match cuts.binary_search_by_key(&i, |c| c.0) {
                Ok(ci) => {
                    let cut = &cuts[ci].1;
                    let all_sub = all.binary_search_by_key(&i, |c| c.0).map_or(cut, |ai| &all[ai].1);
                    self.plan_of(p, t, cut, all_sub)
                }
                Err(_) => Plan::Value(p, t),
            }
        }).collect())
    }

    /// `x?`
    pub(super) fn attempt(&mut self, n: Node, to: To) -> Value {
        let t = self.c.ty(n.a);
        let is_place = self.is_place(n.a);
        let p = if is_place { self.raw_place(n.a, false) } else { let p = self.new_place(t, false); self.expr_into(n.a, p, t); p };
        let p = self.stable(p, CF);
        let option = self.tt.kind(t) == Some(Kind::Option);
        let (some, none) = (self.label(), self.label());
        let cond = self.second(p, t);
        self.end(Term::Branch { cond, then: if option { some } else { none }, els: if option { none } else { some } });
        self.place_label(none);
        // The other parts of what the function returns.
        let ret = self.returned;
        let out = self.target(To::Return, ret);
        let out = self.stable(out, CF);
        // A `ControlFlow` is made as a whole.
        let flow = !option && self.tt.kind(ret) != Some(Kind::Result);
        if flow {
            self.homes[n.c as usize] = self.field(p, t, 1).0;
            self.expr_into(n.b, out, ret);
        } else { self.set_way(out, ret, !option as u32) }
        if !option && !flow {
            let ((from, e), (at, _)) = (self.field(p, t, 1), self.field(out, ret, 1));
            if n.b != NONE {
                self.homes[n.c as usize] = from;
                self.expr_into(n.b, at, self.field(out, ret, 1).1);
            } else {
                self.copy(from, at, e);
                if self.let_go(p, t, e, is_place) { self.forget(from, e) }
            }
        }
        let early = std::mem::replace(&mut self.early, true);
        self.landed(out, ret, To::Return);
        self.early = early;
        self.place_label(some);
        if self.tt.parts(t, if option { Kind::Option } else { Kind::Result }).first().is_some_and(|v| self.c.vars.find(*v) == NEVER) {
            self.end(Term::Unreachable);
            return NO_VALUE;
        }
        let (from, value) = self.field(p, t, 0);
        let (from, moved) = self.let_go_first(p, t, (from, value), is_place);
        self.hand(from, value, to, moved)
    }

    /// `x as T` for an enum without values in it.
    pub(super) fn number_of_variant(&mut self, n: Node) -> Value {
        let (t, to) = (self.ty(n.a), machine(n.op as Tv));
        let p = self.place(n.a, false);
        let shape = self.shape(t);
        let v = self.way_at(p, &shape);
        self.variant_number(v, t, to)
    }
    /// The same as `to` (`Ty::I64` or `Ty::U64`), for casts of a unit enum to `i128`/`u128`.
    pub(super) fn number_of_variant_as(&mut self, n: Node, to: Ty) -> Value {
        let t = self.ty(n.a);
        let p = self.place(n.a, false);
        let shape = self.shape(t);
        let v = self.way_at(p, &shape);
        self.variant_number(v, t, to)
    }
    /// The number that the declaration gives a variant, of which this is the place in the list.
    pub(super) fn variant_number(&mut self, (mut v, tag): (Value, Ty), t: Tv, to: Ty) -> Value {
        let numbers: Vec<i64> = self.tt.as_struct(t).map_or(vec![], |s| self.tt.variants_of(s).iter().map(|v| v.number as i64).collect());
        // How much more than its place in the list the number of a variant is.
        let more = |i: usize| numbers[i].wrapping_sub(i as i64);
        let same = (1..numbers.len()).all(|i| more(i) == more(0));
        if same && more(0) == 0 { return if tag == to { v } else { self.emit(Inst::Cast { from: tag, to, a: v }) } }
        let by = if same { self.constant(Ty::I64, more(0) as u64) } else {
            let held = self.keep_as(v, tag);
            let (by, join) = (self.new_local(Ty::I64), self.label());
            let mut cases: Vec<(i128, i128, Label)> = vec![];
            let mut what = vec![];
            for i in 0..numbers.len() {
                let label = match what.iter().find(|w: &&(Label, i64)| w.1 == more(i)) { Some(w) => w.0, None => { let l = self.label(); what.push((l, more(i))); l } };
                cases.push((i as i128, i as i128, label));
            }
            let v2 = self.take(held);
            self.branch_on(v2, tag, cases);
            for (label, more) in what {
                self.place_label(label);
                let c = self.constant(Ty::I64, more as u64);
                self.emit(Inst::Set(by, c));
                self.jump(join);
            }
            self.place_label(join);
            v = self.take(held);
            self.emit(Inst::Get(by))
        };
        let v = self.emit(Inst::Cast { from: tag, to: Ty::I64, a: v });
        let v = self.plain(BinOp::Add, Ty::I64, v, by);
        if to == Ty::I64 { v } else { self.emit(Inst::Cast { from: Ty::I64, to, a: v }) }
    }
}

/// Interned decision-tree states; switches from linear scan to a map once `lefts` grows past 16.
#[derive(Default)]
struct States {
    lefts: Vec<Left>,
    seen: Option<HashMap<Left, u32>>,
    /// For a list and a spot, where which test on it is. None: it was asked for once.
    runs: HashMap<(*const List, u32), Option<Run>>,
    /// How many rows from which on have a test on each spot, for a long list.
    counts: Counts,
}
/// The rows of a list by their test on a spot, and those that may still fit if another one's is about one value and holds.
struct Run { same: HashMap<u64, Vec<u32>>, open: Vec<u32> }
struct Counts { of: *const List, from: usize, to: usize, rows: Vec<u32>, last: Vec<u32>, turn: u32 }
impl Default for Counts { fn default() -> Self { Counts { of: std::ptr::null(), from: 0, to: 0, rows: vec![], last: vec![], turn: 0 } } }
impl Counts {
    /// One more or less for each spot that a row has a test on.
    fn count(&mut self, m: &Choice, (row, tests): &(u32, Rc<[u32]>), by: u32) {
        self.turn += 1;
        for t in tests.iter() {
            let s = m.rows[*row as usize].tests[*t as usize].0 as usize;
            if self.last[s] != self.turn { self.last[s] = self.turn; self.rows[s] = self.rows[s].wrapping_add(by) }
        }
    }
    /// The step before was mostly one with a few more of the same list.
    fn of(&mut self, m: &Choice, left: &Left) -> &[u32] {
        if self.of == Rc::as_ptr(&left.all) && self.to == left.to && self.from <= left.from {
            for r in &left.all.rows[self.from..left.from] { self.count(m, r, u32::MAX) }
        } else {
            *self = Counts { of: Rc::as_ptr(&left.all), to: left.to, from: 0, rows: vec![0; m.spots.len()], last: vec![0; m.spots.len()], turn: 0 };
            for r in left.iter() { self.count(m, r, 1) }
        }
        self.from = left.from;
        &self.rows
    }
}
impl States {
    /// The step with these rows left, which may be there already.
    fn next(&mut self, m: &Choice, mut left: Left) -> u32 {
        // After a row that surely fits, no other matters.
        if !std::mem::replace(&mut left.cut, true) && let Some(i) = left.iter().position(|r| fits(m, r)) {
            left.to = left.from + i + 1;
            // The others need not stay.
            if left.len() < left.all.rows.len() / 2 && Rc::strong_count(&left.all) == 1 { left = Left { cut: true, ..left.to_vec().into() } }
        }
        if let Some(seen) = &mut self.seen {
            if let Some(&id) = seen.get(&left) { return id }
            let id = self.lefts.len() as u32;
            seen.insert(left.clone(), id);
            self.lefts.push(left);
            return id;
        }
        if let Some(i) = self.lefts.iter().rposition(|l| *l == left) { return i as u32 }
        let id = self.lefts.len() as u32;
        self.lefts.push(left);
        if self.lefts.len() == 16 {
            let mut map = HashMap::with_capacity(32);
            for (i, l) in self.lefts.iter().enumerate() { map.insert(l.clone(), i as u32); }
            self.seen = Some(map);
        }
        id
    }
}
impl States {
    /// What is left if the test of the first row holds, and if not, as `Lower::look` says. Many rows in a line may have
    /// a test on the same spot: where each of them is needs to be found out only once.
    fn run(&mut self, m: &Choice, left: &Left, spot: u32, test: &Test) -> Option<(Left, Left)> {
        let run = match self.runs.entry((Rc::as_ptr(&left.all), spot)) {
            Entry::Vacant(e) => { e.insert(None); return None }
            Entry::Occupied(e) => e.into_mut(),
        };
        let rows = &left.all.rows;
        let on = |i: u32| { let (row, tests) = &rows[i as usize]; let all = &m.rows[*row as usize].tests; tests.iter().position(|t| all[*t as usize].0 == spot).map(|k| (k, &all[tests[k] as usize].1)) };
        let run = run.get_or_insert_with(|| {
            let mut run = Run { same: HashMap::new(), open: vec![] };
            for i in 0..rows.len() as u32 {
                let t = on(i);
                if let Some((_, t)) = t { run.same.entry(t.number()).or_default().push(i) }
                if t.is_none_or(|t| !t.1.is_one()) { run.open.push(i) }
                // Where there are two of them the other one says something too.
                let (row, tests) = &rows[i as usize];
                if tests.iter().filter(|t| m.rows[*row as usize].tests[**t as usize].0 == spot).count() > 1 { return Run { same: HashMap::new(), open: vec![] } }
            }
            run
        });
        let same = run.same.get(&test.number())?;
        let same = &same[same.partition_point(|i| (*i as usize) < left.from)..];
        // Another row that has it stays neither here nor there.
        if same.first() != Some(&(left.from as u32)) || same.get(1).is_some_and(|i| (*i as usize) < left.to) { return None }
        let without = |i: usize, k: usize| (rows[i].0, rows[i].1.iter().enumerate().filter(|t| t.0 != k).map(|t| *t.1).collect::<Rc<[u32]>>());
        let mut yes: Rows = vec![without(left.from, on(left.from as u32)?.0)];
        if !fits(m, &yes[0]) {
            if test.is_one() {
                let open = &run.open[run.open.partition_point(|i| (*i as usize) < left.from)..];
                for r in open.iter().map(|i| *i as usize).take_while(|i| *i < left.to) { yes.push(rows[r].clone()) }
            } else { yes.extend_from_slice(&left[1..]) }
        }
        Some((yes.into(), left.after_first()))
    }
}
/// Does this row fit whatever the value is?
fn fits(m: &Choice, (row, tests): &(u32, Rc<[u32]>)) -> bool { tests.is_empty() && m.guards[m.rows[*row as usize].arm as usize] == NONE }
/// A test of the first row to do now: one on a spot that is surely there, and that says something
/// about as many rows as possible.
fn pick<'m>(m: &'m Choice, left: &Left, row: u32, tests: &[u32], states: &mut States) -> (u32, &'m Test) {
    let all = &m.rows[row as usize].tests;
    // The length of a string literal is tested before its bytes.
    if m.spots[0].ty == REF_STR {
        let (spot, test) = &all[tests[0] as usize];
        return (*spot, test);
    }
    let spot = |t: u32| all[t as usize].0;
    let mut best = (tests[0], 0);
    if tests.len() > 1 {
        // Of each spot: the rows with a test on it, the last of them, whether this row has one, and its length if that is tested.
        #[derive(Clone)]
        struct Seen { rows: usize, last: usize, here: bool, length: u32 }
        let mut seen = vec![Seen { rows: 0, last: 0, here: false, length: NONE }; m.spots.len()];
        if left.len() >= 64 {
            for (s, n) in seen.iter_mut().zip(states.counts.of(m, left)) { s.rows = *n as usize }
        } else { for (i, (row, tests)) in left.iter().enumerate() {
            for t in tests.iter() {
                let s = &mut seen[m.rows[*row as usize].tests[*t as usize].0 as usize];
                if s.last != i + 1 { (s.rows, s.last) = (s.rows + 1, i + 1) }
            }
        } }
        for &t in tests {
            seen[spot(t) as usize].here = true;
            let s = &m.spots[spot(t) as usize];
            if s.part == LENGTH { seen[s.up as usize].length = spot(t) }
        }
        // An element is only there if the length is right.
        let waits = |mut s: u32| {
            while s != 0 {
                let up = m.spots[s as usize].up;
                let of = &seen[up as usize];
                if of.here || of.length != NONE && of.length != s { return true }
                s = up;
            }
            false
        };
        for &t in tests {
            let n = seen[spot(t) as usize].rows;
            if n > best.1 && !waits(spot(t)) { best = (t, n) }
        }
    }
    let (s, test) = &all[best.0 as usize];
    (*s, test)
}

#[derive(Clone, Copy)]
pub(super) enum Up {
    Field(u32),
    Boxed,
}
fn wrap_steps(mut cut: Cut, steps: &[Up]) -> Cut {
    for &step in steps.iter().rev() {
        cut = match step {
            Up::Field(f) => Cut::Fields(vec![(f, cut)]),
            Up::Boxed => Cut::Box(Box::new(cut)),
        };
    }
    cut
}

#[derive(Clone, PartialEq)]
pub(super) enum Cut {
    All,
    /// Enum inside an array whose moved variants lie in `min..=max` (no inner array cut).
    Ways(u32, u32),
    Array(Vec<Option<Cut>>),
    Fields(Vec<(u32, Cut)>),
    /// Enum with moved variant bounds `(min, max)` and per-variant inner array cuts (sorted by variant).
    Enum(u32, u32, Vec<(u32, Vec<(u32, Cut)>)>),
    Box(Box<Cut>),
}
impl Cut {
    pub(super) fn is_empty(&self) -> bool {
        match self {
            Cut::Fields(v) => v.is_empty(),
            Cut::Enum(_, _, v) => v.is_empty(),
            Cut::Box(s) => s.is_empty(),
            _ => false,
        }
    }
}
fn insert_field(list: &mut Vec<(u32, Cut)>, f: u32, c: Cut) {
    if list.last().is_none_or(|&(lf, _)| f > lf) {
        list.push((f, c));
        return;
    }
    match list.binary_search_by_key(&f, |&(ef, _)| ef) {
        Ok(i) => merge_cut_into(&mut list[i].1, c),
        Err(i) => list.insert(i, (f, c)),
    }
}
pub(super) fn merge_cut(mut a: Cut, b: Cut) -> Cut {
    merge_cut_into(&mut a, b);
    a
}
fn join_loop_state(dst: &mut [Option<Cut>], src: &[Option<Cut>]) -> bool {
    let mut changed = false;
    for (d, s) in dst.iter_mut().zip(src) {
        let Some(sc) = s else { continue };
        match d {
            Some(old) => {
                let before = old.clone();
                merge_cut_into(old, sc.clone());
                if *old != before { changed = true }
            }
            slot => { *slot = Some(sc.clone()); changed = true }
        }
    }
    changed
}
pub(super) fn merge_cut_into(dst: &mut Cut, src: Cut) {
    match (dst, src) {
        (_, Cut::All) => {}
        (d @ Cut::All, other) => *d = other,
        (Cut::Ways(a, b), Cut::Ways(c, d)) => { *a = (*a).min(c); *b = (*b).max(d); }
        (Cut::Enum(a, b, _), Cut::Ways(c, d)) => { *a = (*a).min(c); *b = (*b).max(d); }
        (d @ Cut::Ways(..), Cut::Enum(c, hi, ways)) => {
            let Cut::Ways(a, b) = *d else { unreachable!() };
            *d = Cut::Enum(a.min(c), b.max(hi), ways);
        }
        (Cut::Array(x), Cut::Array(y)) => {
            for (s, t) in x.iter_mut().zip(y) {
                if let Some(t) = t {
                    match s {
                        Some(old) => merge_cut_into(old, t),
                        None => *s = Some(t),
                    }
                }
            }
        }
        (Cut::Fields(x), Cut::Fields(y)) => {
            for (f, c) in y { insert_field(x, f, c) }
        }
        (Cut::Enum(a, b, x), Cut::Enum(c, d, y)) => {
            *a = (*a).min(c);
            *b = (*b).max(d);
            for (w, fc) in y {
                if x.last().is_none_or(|&(lw, _)| w > lw) {
                    x.push((w, fc));
                } else {
                    match x.binary_search_by_key(&w, |&(ew, _)| ew) {
                        Ok(i) => for (f, c) in fc { insert_field(&mut x[i].1, f, c) },
                        Err(i) => x.insert(i, (w, fc)),
                    }
                }
            }
        }
        (Cut::Box(x), Cut::Box(y)) => merge_cut_into(x, *y),
        _ => {}
    }
}
