//! Patterns: `match`, `if let` and the like, and `?`.
//!
//! The patterns of all arms become rows of tests on spots, which are parts of the value. From
//! the rows comes a plan: each step looks at a spot that nothing is known of yet, and goes on
//! with the rows that still fit. Steps with the same rows left are one step. So nothing is
//! tested twice, and what an arm does is there only once.
use super::*;
use crate::check::children;
use crate::consts;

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
    /// All of these hold for the decimal.
    Decimal(Vec<(CmpOp, u64)>),
    /// All of these hold for the 128-bit integer.
    Wide(Vec<(CmpOp, u128)>),
}

/// What must hold for an arm, and what its names then stand for.
#[derive(Clone, Default)]
struct Row {
    arm: u32,
    /// What decides whether a spot is there comes before the tests on it.
    tests: Vec<(u32, Test)>,
    /// Declaration, spot, and whether it is a reference to that.
    names: Vec<(u32, u32, bool)>,
}

/// The value that patterns are about, and the patterns.
#[derive(Default)]
pub(super) struct Choice {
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
}

/// The rows that are left, each with the tests that are left.
type Left = Vec<(u32, Rc<[u32]>)>;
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
    /// Add what the pattern says of a spot to each of the rows, which are several after a `|`.
    fn rows_of(&mut self, m: &mut Choice, id: u32, mut spot: u32, mut rows: Vec<Row>) -> Vec<Row> {
        let p = self.p.pats[id as usize];
        if p.kind == P::Bind {
            for r in &mut rows { r.names.push((p.b, spot, p.flags & (BY_REFERENCE | IMPLICIT) != 0)) }
            let sub = self.p.extra[p.a as usize + 3];
            return if sub == NONE { rows } else { self.rows_of(m, sub, spot, rows) };
        }
        if p.kind == P::Or && self.numbers_in(id).is_none() {
            let mut all = vec![];
            for i in 0..p.b { all.extend(self.rows_of(m, self.p.extra[(p.a + i) as usize], spot, rows.clone())) }
            return all;
        }
        let mut one = id;
        while self.p.pats[one as usize].kind == P::Or { one = self.p.extra[self.p.pats[one as usize].a as usize] }
        for _ in 0..self.c.pats[one as usize].refs { spot = self.spot(m, spot, BEHIND) }
        let mut test = |spot: u32, t: Test| for r in &mut rows { r.tests.push((spot, t.clone())) };
        let t = m.spots[spot as usize].ty;
        if let Some(list) = self.numbers_in(id) {
            if list[0] != self.numbers_of(t) { test(spot, Test::In(list)) }
            return rows;
        }
        match p.kind {
            P::Value if is_float_ty(t) => test(spot, Test::Decimal(vec![(CmpOp::Eq, self.bits(p.a))])),
            P::Value if is_128_ty(t) => test(spot, Test::Wide(vec![(CmpOp::Eq, self.bits128(p.a))])),
            P::Value => {
                // The same text in several patterns is one test.
                let s = self.p.nodes[p.a as usize].a;
                let first = self.p.strs.iter().position(|o| *o == self.p.strs[s as usize]);
                test(spot, Test::Text(first.map_or(s, |i| i as u32)));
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
            P::Ref => return self.rows_of(m, p.a, spot, rows),
            P::Tuple | P::Variant | P::Struct => {
                if p.kind != P::Tuple && p.c != NONE && self.shape(t).ways.len() > 1 { test(spot, Test::In(vec![(p.c as i128, p.c as i128)])) }
                for (part, q) in children(&self.p, &self.tt, &p, t) {
                    let inner = self.spot(m, spot, part);
                    rows = self.rows_of(m, q, inner, rows);
                }
            }
            P::List => {
                if self.tt.kind(t) == Some(Kind::Slice) {
                    let given = (0..p.b).filter(|i| !self.p.is_rest(self.p.extra[(p.a + i) as usize])).count() as i128;
                    let most = if given < p.b as i128 { self.numbers_of(USIZE).1 } else { given };
                    let length = self.spot(m, spot, LENGTH);
                    if given > 0 || most == 0 { for r in &mut rows { r.tests.push((length, Test::In(vec![(given, most)]))) } }
                }
                for (part, q) in children(&self.p, &self.tt, &p, t) {
                    // From the end, the same element is the same whatever else a pattern asks for.
                    let part = if part >> 28 == BACK >> 28 { BACK | ends(part).1 } else { part };
                    let inner = self.spot(m, spot, part);
                    rows = self.rows_of(m, q, inner, rows);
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
        let first = m.rows.iter().enumerate().map(|(i, r)| (i as u32, (0..r.tests.len() as u32).collect())).collect();
        let mut lefts: Vec<Left> = vec![];
        let mut steps = vec![];
        next(m, first, &mut lefts);
        while steps.len() < lefts.len() {
            let left = lefts[steps.len()].clone();
            let step = match left.first() {
                None => Step::Never,
                Some((row, tests)) if tests.is_empty() => {
                    let guard = m.guards[m.rows[*row as usize].arm as usize] != NONE;
                    Step::Fits(*row, if guard { next(m, left[1..].to_vec(), &mut lefts) } else { NONE })
                }
                Some((row, tests)) => self.look(m, &left, pick(m, &left, *row, tests), &mut lefts),
            };
            steps.push(step);
        }
        (steps, lefts)
    }
    /// Look at a spot: what is left in each case.
    fn look(&self, m: &Choice, left: &Left, (spot, test): (u32, &Test), lefts: &mut Vec<Left>) -> Step {
        // What is left of each row if its test on the spot is known to hold or not.
        let after = |holds: &dyn Fn(&Test) -> Option<bool>| -> Left {
            left.iter().filter_map(|(row, tests)| {
                let all = &m.rows[*row as usize].tests;
                let Some(i) = tests.iter().position(|t| all[*t as usize].0 == spot && holds(&all[*t as usize].1).is_some()) else { return Some((*row, tests.clone())) };
                if holds(&all[tests[i] as usize].1) == Some(false) { return None }
                Some((*row, tests.iter().enumerate().filter(|t| t.0 != i).map(|t| *t.1).collect()))
            }).collect()
        };
        if !matches!(test, Test::In(_)) {
            let yes = after(&|t| if t == test { Some(true) } else if let (Test::Text(_), Test::Text(_)) = (t, test) { Some(false) } else { None });
            let no = after(&|t| if t == test { Some(false) } else { None });
            let yes = next(m, yes, lefts);
            return Step::Other(spot, test.clone(), yes, next(m, no, lefts));
        }
        let (least, most) = self.numbers_of(m.spots[spot as usize].ty);
        let mut cuts = vec![least];
        for (row, tests) in left {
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
            let step = next(m, after(&|t| match t { Test::In(list) => Some(list.iter().any(|r| r.0 <= from && to <= r.1)), _ => None }), lefts);
            match cases.last_mut() { Some(c) if c.2 == step => c.1 = to, _ => cases.push((from, to, step)) }
        }
        Step::Numbers(spot, cases)
    }
    /// The variants that are known at each step, whatever way leads there.
    fn known_ways(&self, m: &Choice, steps: &[Step], lefts: &[Left]) -> Vec<Vec<(u32, u32)>> {
        let mut known: Vec<Option<Vec<(u32, u32)>>> = steps.iter().map(|_| None).collect();
        known[0] = Some(vec![]);
        // Every step leaves less than the one before.
        let size = |i: usize| lefts[i].iter().map(|r| 1 + r.1.len()).sum::<usize>();
        let mut order: Vec<usize> = (0..steps.len()).collect();
        order.sort_by_key(|i| std::cmp::Reverse(size(*i)));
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

    /// Evaluate what patterns are about. `arms`: the pattern and condition of each, and NONE as
    /// the pattern of what happens if no other fits.
    fn prepare(&mut self, of: u32, arms: &[(u32, u32)]) -> Choice {
        let t = self.c.ty(of);
        let mut m = Choice { spots: vec![Spot { up: NONE, part: 0, ty: t }], ..Choice::default() };
        for (i, &(p, guard)) in arms.iter().enumerate() {
            m.guards.push(guard);
            let row = vec![Row { arm: i as u32, ..Row::default() }];
            let rows = if p == NONE { row } else { self.rows_of(&mut m, p, 0, row) };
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
        let names = || m.rows.iter().flat_map(|r| &r.names);
        let (mem, all) = (names().any(|n| n.2), names().any(|n| n.1 == 0));
        if self.is_place(of) {
            let p = self.raw_place(of, mem);
            m.whole = Some(self.stable(p, CF));
        } else if self.tt.is_ref(t) && !self.is_wide(t) && !all {
            self.keep_borrowed(self.p.nodes[of as usize]);
            let p = self.place(of, mem);
            m.behind = Some(self.stable(p, CF));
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
        let labels: Vec<Label> = steps.iter().map(|_| self.label()).collect();
        // Arms that several steps lead to, and what is in `drops` there.
        let mut shared: Vec<(u32, Label, Vec<Owned>, usize)> = vec![];
        let mut placed = vec![false; steps.len()];
        let mut todo = vec![0];
        placed[0] = true;
        while let Some(i) = todo.pop() {
            if i != 0 { self.place_label(labels[i as usize]) }
            let mut go: Vec<u32> = vec![];
            match &steps[i as usize] {
                Step::Never => self.end(Term::Unreachable),
                Step::Numbers(spot, cases) => {
                    let (p, t) = (self.place_of(m, *spot), m.spots[*spot as usize].ty);
                    let ty = if t < PRIMS { machine(t) } else { self.shape(t).tag };
                    let v = if cases.len() > 1 { self.load(p, ty) } else { NO_VALUE };
                    self.branch_on(v, ty, cases.iter().map(|c| (c.0, c.1, labels[c.2 as usize])).collect());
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
            // A guard that is always true goes nowhere else.
            go.retain(|i| self.labels[labels[*i as usize].0 as usize] != UNUSED);
            for i in go.into_iter().rev() { if !std::mem::replace(&mut placed[i as usize], true) { todo.push(i) } }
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
            if still || !m.temp { let from = self.place_of(m, spot); self.forget(from, t) }
            self.own(self.homes[d as usize], t);
        }
    }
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
        let most = cases.iter().map(|c| c.2).max_by_key(|l| cases.iter().filter(|c| c.2 == *l).count()).unwrap_or(first.2);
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

    fn is_between(&mut self, ty: Ty, a: Value, from: i128, to: i128) -> Value {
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
        self.split_choice(n.a, &m);
        // References to what is left of the value may be in the result.
        let base = self.drops.len();
        let join = self.label();
        self.choose(&m, |l, arm, _| {
            let body = word(l, arm, 2);
            match goal {
                Goal::To(to) => { l.expr(body, to); l.unwind(base); l.jump(join) }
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
        self.split_choice(n.b, &m);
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
        if n.c == NONE || !m.loud { self.split_choice(n.b, &m) }
        let base = self.drops.len();
        let (fits, mut names) = (self.label(), vec![]);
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
            if n.c != NONE { l.jump(fits) }
        });
        if n.c != NONE {
            self.place_label(fits);
            if m.loud { self.split_choice(n.b, &m) }
        }
        for o in &mut rest { o.lasts = n.flags & HELD != 0 }
        self.drops.append(&mut rest);
        if n.flags & HELD != 0 && m.loud { self.drops[base - 1].lasts = true }
        self.unwind(temps);
        for o in &mut self.drops[temps..] { o.lasts = false }
        self.drops.append(&mut names);
    }

    /// Split the drop plan of a value when patterns move out of an array in it:
    /// rustc drops remaining contiguous array runs in reverse index order (forward within each run).
    #[cold]
    #[inline(never)]
    fn split_choice(&mut self, of: u32, m: &Choice) {
        if m.spots.len() <= 1 { return }
        let Some(whole) = m.whole else { return };
        if !m.spots.iter().any(|s| self.tt.kind(s.ty) == Some(Kind::Array)) { return }
        if !self.tt.is_loud(&self.c.vars, m.spots[0].ty) { return }
        let mut cut: Option<Cut> = None;
        for row in &m.rows {
            for &(_, spot, by_ref) in &row.names {
                if by_ref || !self.tt.owns(&self.c.vars, m.spots[spot as usize].ty) { continue }
                let mut steps = vec![];
                let (mut cur, mut has_arr, mut ok) = (spot, false, true);
                while cur != 0 {
                    let s = &m.spots[cur as usize];
                    if s.part == BEHIND || s.part == LENGTH { ok = false; break }
                    let up_ty = m.spots[s.up as usize].ty;
                    if self.tt.kind(up_ty) == Some(Kind::Array) { has_arr = true }
                    steps.push((s.up, s.part));
                    cur = s.up;
                }
                if !ok || !has_arr { continue }
                steps.reverse();
                let sub = self.cut_from_steps(m, &steps);
                cut = Some(match cut { Some(old) => merge_cut(old, sub), None => sub });
            }
        }
        let Some(mut cut) = cut else { return };
        let root_p = if m.loud {
            whole
        } else {
            let (mut cur, mut fields) = (of, vec![]);
            let root = loop {
                let n = self.p.nodes[cur as usize];
                match n.kind {
                    K::Path => break self.own_place(self.homes[n.c as usize], self.c.ty(cur)),
                    K::Field => {
                        let t = self.ty(n.a);
                        if n.b == BOXED && self.tt.boxed(t).is_some() { return }
                        fields.push(n.b);
                        cur = n.a;
                    }
                    _ => return,
                }
            };
            for f in fields { cut = Cut::Fields(vec![(f, cut)]) }
            root
        };
        let Some((idx, plan)) = self.find_plan(root_p) else { return };
        let plan = self.apply_cut(plan, &cut);
        self.set_plan(idx, root_p, plan);
    }
    fn cut_from_steps(&self, m: &Choice, steps: &[(u32, u32)]) -> Cut {
        let Some(&(up, part)) = steps.first() else { return Cut::All };
        let rest = &steps[1..];
        let t = m.spots[up as usize].ty;
        if let Some(d) = self.tt.get(t).filter(|d| d.kind == Kind::Array) {
            let mut slots = vec![None; d.len as usize];
            if part >= SPAN {
                let (from, to) = ends(part);
                for i in from..to { if let Some(s) = slots.get_mut(i as usize) { *s = Some(Cut::All) } }
            } else if (part as usize) < slots.len() {
                slots[part as usize] = Some(self.cut_from_steps(m, rest));
            }
            return Cut::Array(slots);
        }
        let sub = self.cut_from_steps(m, rest);
        let shape = self.shape(t);
        if shape.tag != Ty::Unit
            && let Some(w) = shape.ways.iter().position(|&(first, count)| part >= first && part < first + count)
        {
            return Cut::Enum(vec![(w as u32, vec![(part, sub)])]);
        }
        Cut::Fields(vec![(part, sub)])
    }
    fn apply_cut(&mut self, plan: Plan, cut: &Cut) -> Plan {
        match (plan, cut) {
            (plan, Cut::All) => plan,
            (Plan::Value(p, t), Cut::Array(slots)) => {
                let Some(d) = self.tt.get(t).filter(|d| d.kind == Kind::Array && d.len as usize == slots.len()) else { return Plan::Value(p, t) };
                if !slots.iter().any(Option::is_some) { return Plan::Value(p, t) }
                let (elem, e) = (self.c.vars.settle(d.elem), self.layout(d.elem));
                let mut pieces: Vec<(u32, u32, Option<&Cut>)> = vec![];
                let mut i = 0usize;
                while i < slots.len() {
                    if let Some(sub) = &slots[i] {
                        pieces.push((i as u32, 1, Some(sub)));
                        i += 1;
                    } else {
                        let start = i;
                        while i < slots.len() && slots[i].is_none() { i += 1 }
                        pieces.push((start as u32, (i - start) as u32, None));
                    }
                }
                let mut out = Vec::with_capacity(pieces.len());
                for (start, len, sub) in pieces.into_iter().rev() {
                    let sp = Self::element(p, e, start as u64);
                    let p_sub = match sub {
                        Some(c) => self.apply_cut(Plan::Value(sp, elem), c),
                        None => {
                            let st = if len == 1 { elem } else { self.tt.def(Kind::Array, elem, len as u64) };
                            Plan::Value(sp, st)
                        }
                    };
                    out.push((start, len, p_sub));
                }
                Plan::Array(out)
            }
            (Plan::Array(items), Cut::Array(slots)) => {
                let mut out = vec![];
                for (start, len, sub) in items {
                    let slice = &slots[start as usize..(start + len) as usize];
                    if !slice.iter().any(Option::is_some) {
                        out.push((start, len, sub));
                    } else if len == 1 {
                        let sub = match &slice[0] { Some(c) => self.apply_cut(sub, c), None => sub };
                        out.push((start, 1, sub));
                    } else {
                        match self.apply_cut(sub, &Cut::Array(slice.to_vec())) {
                            Plan::Array(more) => for (s, l, p) in more { out.push((start + s, l, p)) },
                            other => out.push((start, len, other)),
                        }
                    }
                }
                Plan::Array(out)
            }
            (Plan::Value(p, t), Cut::Fields(fcuts)) => {
                let shape = self.shape(t);
                let mut out = vec![];
                for i in 0..shape.parts.len() as u32 {
                    let (fp, ft) = self.field(p, t, i);
                    if !self.tt.owns(&self.c.vars, ft) { continue }
                    let sub = match fcuts.iter().find(|(f, _)| *f == i) {
                        Some((_, c)) => self.apply_cut(Plan::Value(fp, ft), c),
                        None => Plan::Value(fp, ft),
                    };
                    out.push((i, sub));
                }
                Plan::Fields(out)
            }
            (Plan::Fields(items), Cut::Fields(fcuts)) => {
                let out = items.into_iter().map(|(i, sub)| {
                    let sub = match fcuts.iter().find(|(f, _)| *f == i) {
                        Some((_, c)) => self.apply_cut(sub, c),
                        None => sub,
                    };
                    (i, sub)
                }).collect();
                Plan::Fields(out)
            }
            (Plan::Value(p, t), Cut::Enum(wcuts)) => {
                let shape = self.shape(t);
                let mut built = vec![];
                for (w, fcuts) in wcuts {
                    let &(first, count) = shape.ways.get(*w as usize).unwrap_or(&(0, 0));
                    let mut fields = vec![];
                    for i in first..first + count {
                        let (fp, ft) = self.field(p, t, i);
                        if !self.tt.owns(&self.c.vars, ft) { continue }
                        let sub = match fcuts.iter().find(|(f, _)| *f == i) {
                            Some((_, c)) => self.apply_cut(Plan::Value(fp, ft), c),
                            None => Plan::Value(fp, ft),
                        };
                        fields.push((i, sub));
                    }
                    built.push((*w, Plan::Fields(fields)));
                }
                Plan::Enum(p, t, built)
            }
            (Plan::Enum(p, t, mut ways), Cut::Enum(wcuts)) => {
                let shape = self.shape(t);
                for (w, fcuts) in wcuts {
                    if let Some((_, existing)) = ways.iter_mut().find(|(ew, _)| ew == w) {
                        let old = std::mem::replace(existing, Plan::Value(Place::Zero, UNIT));
                        *existing = self.apply_cut(old, &Cut::Fields(fcuts.clone()));
                    } else {
                        let &(first, count) = shape.ways.get(*w as usize).unwrap_or(&(0, 0));
                        let mut fields = vec![];
                        for i in first..first + count {
                            let (fp, ft) = self.field(p, t, i);
                            if !self.tt.owns(&self.c.vars, ft) { continue }
                            let sub = match fcuts.iter().find(|(f, _)| *f == i) {
                                Some((_, c)) => self.apply_cut(Plan::Value(fp, ft), c),
                                None => Plan::Value(fp, ft),
                            };
                            fields.push((i, sub));
                        }
                        ways.push((*w, Plan::Fields(fields)));
                    }
                }
                Plan::Enum(p, t, ways)
            }
            (plan, _) => plan,
        }
    }

    /// `x?`
    pub(super) fn attempt(&mut self, n: Node, to: To) -> Value {
        let t = self.c.ty(n.a);
        let is_place = self.is_place(n.a);
        let p = if is_place { self.raw_place(n.a, false) } else { let p = self.new_place(t, false); self.expr_into(n.a, p, t); p };
        let p = self.stable(p, CF);
        let option = self.tt.kind(t) == Some(Kind::Option);
        let (some, none) = (self.label(), self.label());
        let cond = self.second(p);
        self.end(Term::Branch { cond, then: if option { some } else { none }, els: if option { none } else { some } });
        self.place_label(none);
        // The other parts of what the function returns.
        let ret = self.returned;
        let out = self.target(To::Return, ret);
        let out = self.stable(out, CF);
        self.set_way(out, ret, !option as u32);
        if !option {
            let ((from, e), (at, _)) = (self.field(p, t, 1), self.field(out, ret, 1));
            if n.b != NONE {
                self.homes[n.c as usize] = from;
                self.expr_into(n.b, at, self.field(out, ret, 1).1);
            } else {
                self.copy(from, at, e);
                if is_place { self.forget(from, e) }
            }
        }
        self.landed(out, ret, To::Return);
        self.place_label(some);
        if self.tt.parts(t, if option { Kind::Option } else { Kind::Result }).first().is_some_and(|v| self.c.vars.find(*v) == NEVER) {
            self.end(Term::Unreachable);
            return NO_VALUE;
        }
        let (from, value) = self.field(p, t, 0);
        self.hand(from, value, to, is_place)
    }

    /// `x as T` for an enum without values in it.
    pub(super) fn number_of_variant(&mut self, n: Node) -> Value {
        let (t, to) = (self.ty(n.a), machine(n.op as Tv));
        let p = self.place(n.a, false);
        let tag = self.shape(t).tag;
        let v = self.load(p, tag);
        self.variant_number(v, t, to)
    }
    /// The same as `to` (`Ty::I64` or `Ty::U64`), for casts of a unit enum to `i128`/`u128`.
    pub(super) fn number_of_variant_as(&mut self, n: Node, to: Ty) -> Value {
        let t = self.ty(n.a);
        let p = self.place(n.a, false);
        let tag = self.shape(t).tag;
        let v = self.load(p, tag);
        self.variant_number(v, t, to)
    }
    /// The number that the declaration gives a variant, of which this is the place in the list.
    pub(super) fn variant_number(&mut self, mut v: Value, t: Tv, to: Ty) -> Value {
        let tag = self.shape(t).tag;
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

/// The step with these rows left, which may be there already.
fn next(m: &Choice, mut left: Left, lefts: &mut Vec<Left>) -> u32 {
    // After a row that surely fits, no other matters.
    if let Some(i) = left.iter().position(|(row, tests)| tests.is_empty() && m.guards[m.rows[*row as usize].arm as usize] == NONE) { left.truncate(i + 1) }
    if let Some(i) = lefts.iter().rposition(|l| *l == left) { return i as u32 }
    lefts.push(left);
    lefts.len() as u32 - 1
}
/// A test of the first row to do now: one on a spot that is surely there, and that says something
/// about as many rows as possible.
fn pick<'m>(m: &'m Choice, left: &Left, row: u32, tests: &[u32]) -> (u32, &'m Test) {
    let all = &m.rows[row as usize].tests;
    // The length of a string literal is tested before its bytes.
    if m.spots[0].ty == REF_STR {
        let (spot, test) = &all[tests[0] as usize];
        return (*spot, test);
    }
    let spot = |t: u32| all[t as usize].0;
    // An element is only there if the length is right.
    let above = |a: u32, s: u32| { if m.spots[a as usize].part == LENGTH { let up = m.spots[a as usize].up; let mut s = s; while s != 0 && m.spots[s as usize].up != up { s = m.spots[s as usize].up } return s != 0 && s != a } let mut s = s; while s != 0 { s = m.spots[s as usize].up; if s == a { return true } } false };
    let score = |s: u32| left.iter().filter(|(row, tests)| tests.iter().any(|t| m.rows[*row as usize].tests[*t as usize].0 == s)).count();
    let mut best = (tests[0], 0);
    if tests.len() > 1 {
        for &t in tests {
            if tests.iter().any(|u| *u != t && above(spot(*u), spot(t))) { continue }
            let n = score(spot(t));
            if n > best.1 { best = (t, n) }
        }
    }
    let (s, test) = &all[best.0 as usize];
    (*s, test)
}

#[derive(Clone)]
enum Cut {
    All,
    Array(Vec<Option<Cut>>),
    Fields(Vec<(u32, Cut)>),
    Enum(Vec<(u32, Vec<(u32, Cut)>)>),
}
fn merge_cut(a: Cut, b: Cut) -> Cut {
    match (a, b) {
        (Cut::All, other) | (other, Cut::All) => other,
        (Cut::Array(mut x), Cut::Array(y)) => {
            for (s, t) in x.iter_mut().zip(y) {
                if let Some(t) = t { *s = Some(match s.take() { Some(old) => merge_cut(old, t), None => t }) }
            }
            Cut::Array(x)
        }
        (Cut::Fields(mut x), Cut::Fields(y)) => {
            for (f, c) in y {
                if let Some((_, old)) = x.iter_mut().find(|(ef, _)| *ef == f) {
                    let prev = std::mem::replace(old, Cut::All);
                    *old = merge_cut(prev, c);
                } else { x.push((f, c)) }
            }
            Cut::Fields(x)
        }
        (Cut::Enum(mut x), Cut::Enum(y)) => {
            for (w, fc) in y {
                if let Some((_, old)) = x.iter_mut().find(|(ew, _)| *ew == w) {
                    let merged = merge_cut(Cut::Fields(std::mem::take(old)), Cut::Fields(fc));
                    if let Cut::Fields(f) = merged { *old = f }
                } else { x.push((w, fc)) }
            }
            Cut::Enum(x)
        }
        (a, _) => a,
    }
}
