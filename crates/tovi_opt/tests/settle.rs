//! Results put together in slots, copied on, given to other functions to fill, and returned
//! early: random functions of which each may call those before it. Only what was written on
//! every way is read, as the front end sees to it.
mod common;
use common::{build::Fun, compare, random::Rng};
use tovi_ir::*;
use tovi_opt::{Options, optimize, pass};
use tovi_ssa::Op;

// Not U64, which text code may read at any address: here a wrong place must be noticed.
const U: Ty = Ty::Usize;
/// 8-byte numbers in a result. Slots have more or fewer.
const CELLS: usize = 4;
type Cells = Vec<bool>;

/// Makes `fn(out, x, &a, &b) -> U64`. The two that are only read come after the slots and the result.
struct Gen<'a> {
    f: Fun,
    r: &'a mut Rng,
    slots: Vec<SlotId>,
    sum: Local,
    /// What is written for certain, in each slot and then in the result.
    ready: Vec<Cells>,
    /// What must stay written, because a loop comes back to where it was.
    keep: Vec<Cells>,
    /// The same at every return so far.
    result: Cells,
    /// What the functions before this one write.
    others: &'a [Cells],
    depth: u32,
}
impl Gen<'_> {
    fn address(&mut self, o: usize) -> Value { match o - o.min(self.slots.len()) { 0 if o < self.slots.len() => self.f.at(self.slots[o]), 0 => self.f.arg(0), k => self.f.arg(k as u32 + 1) } }
    /// Gives `o` the result of a function, which looks at two things that are written already, or twice at the same one.
    fn call(&mut self, o: usize) -> bool {
        let k = self.r.below(self.others.len());
        let mut new = self.ready[o].clone();
        if new.len() < CELLS { return false }
        let first = self.r.below(new.len() - CELLS + 1);
        new[first..first + CELLS].copy_from_slice(&self.others[k]);
        let mut good = vec![];
        for (i, r) in self.ready.iter().enumerate() { for y in 0..(r.len() + 1).saturating_sub(CELLS) { if i != o && r[y..y + CELLS].iter().all(|&x| x) { good.push((i, y)) } } }
        // Slots more often than what this function was given itself.
        let own: Vec<_> = good.iter().copied().filter(|g| g.0 < self.slots.len()).collect();
        let mut pick = || if own.is_empty() || self.r.one_in(4) { self.r.pick(&good) } else { self.r.pick(&own) };
        let (a, b) = (pick(), pick());
        if !self.becomes(o, new) { return false }
        let mut args = vec![];
        for (i, y) in [(o, first), a, b] { let (at, off) = (self.address(i), self.f.u(y as u64 * 8)); args.push(self.f.bin(BinOp::Add, Ty::Usize, at, off)) }
        args.insert(1, self.f.get(self.sum));
        let v = self.f.call(k as u32, &args, U);
        self.add(v);
        true
    }
    fn add(&mut self, v: Value) {
        let (old, k, pos) = (self.f.get(self.sum), self.f.c(U, 31), self.f.pos());
        let old = self.f.i(Inst::Bin { op: BinOp::Mul, ty: U, a: old, b: k, trap: false, pos });
        let v = self.f.bin(BinOp::Xor, U, old, v);
        self.f.set(self.sum, v);
    }
    /// Is it fine that these cells of `o` are now as `new` says?
    fn becomes(&mut self, o: usize, new: Cells) -> bool {
        if (0..new.len()).any(|c| self.keep[o][c] && !new[c]) { return false }
        self.ready[o] = new;
        true
    }
    fn copy(&mut self, to: usize, o: usize, n: usize) -> bool {
        if o == to { return false }
        let (x, y) = (self.r.below(self.ready[to].len() - n + 1), self.r.below(self.ready[o].len() - n + 1));
        let mut new = self.ready[to].clone();
        new[x..x + n].copy_from_slice(&self.ready[o][y..y + n]);
        if !self.becomes(to, new) { return false }
        // Number by number, as small structs are copied, perhaps with a write in between.
        if self.ready[o][y..y + n].iter().all(|&r| r) && self.r.one_in(2) {
            let from = self.address(o);
            let list: Vec<Value> = (0..n).map(|c| self.f.load(U, from, (y + c) as i32 * 8)).collect();
            if self.r.one_in(5) {
                let i = if o <= self.slots.len() && self.r.one_in(2) { o } else { to };
                let (at, c, v) = (self.address(i), self.r.below(self.ready[i].len()), self.f.get(self.sum));
                self.f.store(U, at, c as i32 * 8, v);
                self.ready[i][c] = true;
            }
            let (to, turn) = (self.address(to), if self.r.one_in(3) { self.r.below(n) } else { 0 });
            for c in (0..n).map(|c| (c + turn) % n) { self.f.store(U, to, (x + c) as i32 * 8, list[c]) }
            return true;
        }
        let (to, from, x, y) = (self.address(to), self.address(o), self.f.u(x as u64 * 8), self.f.u(y as u64 * 8));
        let (to, from) = (self.f.bin(BinOp::Add, Ty::Usize, to, x), self.f.bin(BinOp::Add, Ty::Usize, from, y));
        self.f.copy(to, from, n as u32 * 8);
        true
    }
    fn condition(&mut self) -> Value {
        let l = self.r.pick(&[Local(1), self.sum]);
        let (v, bit, zero) = (self.f.get(l), self.f.c(U, 1 << self.r.below(5)), self.f.c(U, 0));
        let v = self.f.bin(BinOp::And, U, v, bit);
        self.f.cmp(CmpOp::Ne, U, v, zero)
    }
    fn here(&self) -> u32 { self.f.f.blocks.len() as u32 }
    fn give_back(&mut self) {
        let v = self.f.get(self.sum);
        self.f.end(self.depth, Term::Return(Some(v)));
        for c in 0..CELLS { self.result[c] &= self.ready[self.slots.len()][c] }
        // Nothing comes after this.
        for r in &mut self.ready { r.fill(true) }
    }
    /// Returns whether control goes on after them.
    fn statements(&mut self, most: usize, nest: u32) -> bool {
        for _ in 0..1 + self.r.below(most) {
            let (o, result) = (self.r.below(self.slots.len() + 1), self.slots.len());
            // What is read may also be one of the two that were given.
            let from = if self.r.one_in(4) { result + 1 + self.r.below(2) } else { o };
            match self.r.below(17) {
                0 | 1 => {
                    let (at, c) = (self.address(o), self.r.below(self.ready[o].len()));
                    let v = if self.r.one_in(2) { self.f.get(self.sum) } else { self.f.c(U, self.r.next()) };
                    self.f.store(U, at, c as i32 * 8, v);
                    self.ready[o][c] = true;
                }
                2..5 => {
                    let o = from;
                    let list: Vec<usize> = (0..self.ready[o].len()).filter(|&c| self.ready[o][c]).collect();
                    if list.is_empty() { continue }
                    let (at, c) = (self.address(o), self.r.pick(&list));
                    let v = self.f.load(U, at, c as i32 * 8);
                    self.add(v);
                }
                5..8 => {
                    let o = from;
                    let to = if self.r.one_in(2) { result } else { self.r.below(result + 1) };
                    let n = self.ready[to].len().min(self.ready[o].len());
                    let n = if self.r.one_in(2) { n } else { 1 + self.r.below(n) };
                    self.copy(to, o, n);
                }
                // From one to the next and the next, each of which has more room.
                13 => {
                    let mut o = o;
                    for c in 0..self.ready[o].len() { let (at, v) = (self.address(o), self.f.get(self.sum)); self.f.store(U, at, c as i32 * 8, v); self.ready[o][c] = true; self.add(v) }
                    for to in (0..=result).cycle().skip(self.r.below(result + 1)).take(result + 1) {
                        if self.ready[to].len() >= self.ready[o].len() && self.copy(to, o, self.ready[o].len()) { o = to }
                    }
                }
                8 if !self.others.is_empty() => {
                    self.call(o);
                }
                // `r = f(&r, &b); r = f(&a, &r);`, each result first in a slot of its own.
                14..17 if !self.others.is_empty() => {
                    for _ in 0..1 + self.r.below(3) {
                        let t = self.r.below(result);
                        if self.ready[t].len() == CELLS && self.call(t) && self.ready[o].len() == CELLS { self.copy(o, t, CELLS); }
                    }
                }
                // Is it the same thing twice?
                12 => {
                    let (a, b) = (self.f.arg(2), self.f.arg(3));
                    let same = self.f.cmp(CmpOp::Eq, Ty::Usize, a, b);
                    let v = self.f.i(Inst::Cast { a: same, from: Ty::Bool, to: U });
                    self.add(v);
                }
                10 | 9 if nest > 0 => {
                    let (c, from, before) = (self.condition(), self.here(), self.ready.clone());
                    self.f.branch(self.depth, c, from + 1, 0);
                    let first = if self.r.one_in(3) { self.statements(3, nest - 1) && { self.give_back(); false } } else { self.statements(4, nest - 1) };
                    let (then, end) = (std::mem::replace(&mut self.ready, before), self.here());
                    if first { self.f.jump(self.depth, 0) }
                    let other = self.here();
                    if let Term::Branch { els, .. } = &mut self.f.f.blocks[from as usize].term { *els = BlockId(other) }
                    let second = self.r.one_in(2) || self.statements(3, nest - 1);
                    if !first && !second { return false }
                    let next = self.here() + second as u32;
                    if second { self.f.jump(self.depth, next) }
                    if first { self.f.f.blocks[end as usize].term = Term::Jump(BlockId(next)) }
                    for (a, b) in self.ready.iter_mut().zip(then) { for c in 0..b.len() { a[c] = a[c] && second || !second && b[c]; if first { a[c] &= b[c] } } }
                }
                11 if nest > 0 && self.r.one_in(2) => {
                    let i = self.f.local(Ty::Usize);
                    let (zero, n, head) = (self.f.u(0), 2 + self.r.below(2) as u64, self.here() + 1);
                    self.f.set(i, zero);
                    self.f.jump(self.depth, head);
                    self.depth += 1;
                    let (x, n) = (self.f.get(i), self.f.u(n));
                    let c = self.f.cmp(CmpOp::Lt, Ty::Usize, x, n);
                    self.f.branch(self.depth, c, head + 1, 0);
                    let (before, keep) = (self.ready.clone(), self.keep.clone());
                    for (k, b) in self.keep.iter_mut().zip(&before) { for c in 0..b.len() { k[c] |= b[c] } }
                    if self.statements(4, nest - 1) {
                        let (x, one) = (self.f.get(i), self.f.u(1));
                        let x = self.f.bin(BinOp::Add, Ty::Usize, x, one);
                        self.f.set(i, x);
                        self.f.jump(self.depth, head);
                    }
                    self.depth -= 1;
                    (self.ready, self.keep) = (before, keep);
                    let after = self.here();
                    if let Term::Branch { els, .. } = &mut self.f.f.blocks[head as usize].term { *els = BlockId(after) }
                }
                _ => {}
            }
        }
        true
    }
}

fn function(r: &mut Rng, sym: u32, others: &[Cells]) -> (IrFn, Cells) {
    let mut f = Fun::new(sym, &[Ty::Usize, U, Ty::Usize, Ty::Usize], U);
    f.f.promises.push(Promise { param: 0, size: CELLS as u32 * 8, unique: true, out: true });
    f.f.promises.extend([2, 3].map(|param| Promise { param, size: CELLS as u32 * 8, unique: false, out: false }));
    let mut none: Vec<Cells> = (0..1 + r.below(4)).map(|_| vec![false; r.pick(&[1, 2, 2, 3, 4, 4, 6])]).collect();
    let slots: Vec<SlotId> = none.iter().map(|n| f.slot(n.len() as u32 * 8, 8)).collect();
    none.push(vec![false; CELLS]);
    none.extend([vec![true; CELLS], vec![true; CELLS]]);
    let sum = f.local(U);
    let x = f.arg(1);
    f.set(sum, x);
    let mut g = Gen { f, r, slots, sum, ready: none.clone(), keep: none, result: vec![true; CELLS], others, depth: 0 };
    if g.statements(12, 2) { g.give_back() }
    (g.f.f, g.result)
}

#[test]
fn results_are_the_same() {
    let mut r = Rng(5);
    let (mut fewer, mut slots) = (0, 0);
    for case in 0..if cfg!(debug_assertions) { 1500 } else { 30_000 } {
        let (mut fns, mut ready) = (vec![], vec![]);
        for sym in 0..1 + r.below(3) as u32 {
            let (f, cells) = function(&mut r, sym, &ready);
            fns.push(f);
            ready.push(cells);
        }
        // Another one looks at the result.
        let mut f = Fun::new(fns.len() as u32, &[U], U);
        let (s, x) = (f.slot(CELLS as u32 * 8, 8), f.arg(0));
        let at = f.at(s);
        let (a, b) = (f.slot(CELLS as u32 * 8, 8), f.slot(CELLS as u32 * 8, 8));
        let given = [a, b].map(|s| { let at = f.at(s); for c in 0..CELLS { let v = f.c(U, r.next()); f.store(U, at, c as i32 * 8, v) } at });
        let mut sum = f.call(fns.len() as u32 - 1, &[at, x, given[0], given[1]], U);
        for c in 0..CELLS { if ready[ready.len() - 1][c] { let v = f.load(U, at, c as i32 * 8); sum = f.bin(BinOp::Xor, U, sum, v) } }
        fns.push(f.ret(Some(sum)));
        let args: Vec<Vec<u64>> = (0..8).map(|_| vec![r.next()]).collect();
        // Without `carry`, which may read a number that was never written, though nothing
        // depends on it. For the interpreter that is a mistake, and here it happens often.
        let sets = [!pass::CARRY, !pass::CARRY & !pass::INLINE, pass::SETTLE, pass::SETTLE | pass::SIMPLIFY | pass::CLEAN | pass::MEMORY];
        for passes in sets {
            if let Err(e) = compare(&fns, fns[fns.len() - 1].sym, &args, Options { overflow_checks: false, passes }, 20_000) { panic!("case {case} passes {passes:#x}: {e}") }
        }
        let left = |passes: u32| -> usize {
            fns.iter().map(|f| {
                let f = optimize(f, &|s| fns.iter().find(|f| f.sym == s), Options { overflow_checks: false, passes }).func;
                let mut used: Vec<u32> = f.blocks.iter().flat_map(|b| &b.nodes).filter_map(|&v| match f.node(v).op { Op::SlotAddr(s) => Some(s.0), _ => None }).collect();
                used.sort();
                used.dedup();
                used.len()
            }).sum()
        };
        let (with, without) = (left(!pass::INLINE), left(!pass::INLINE & !pass::SETTLE));
        slots += without;
        fewer += without.saturating_sub(with);
    }
    eprintln!("{fewer} of {slots} slots went away");
    assert!(fewer * 10 > slots);
}

/// A function that calls itself could do anything with addresses, but not with that of its result.
#[test]
fn a_result_of_the_function_itself() {
    let mut f = Fun::new(0, &[Ty::Usize, U], U);
    f.f.promises.push(Promise { param: 0, size: CELLS as u32 * 8, unique: true, out: true });
    let s = f.slot(CELLS as u32 * 8, 8);
    let (x, zero) = (f.arg(1), f.c(U, 0));
    let c = f.cmp(CmpOp::Eq, U, x, zero);
    f.branch(0, c, 1, 2);
    let at = f.arg(0);
    for c in 0..CELLS { let v = f.c(U, 7 + c as u64); f.store(U, at, c as i32 * 8, v) }
    let v = f.c(U, 5);
    f.end(0, Term::Return(Some(v)));
    let (at, x, one) = (f.at(s), f.arg(1), f.c(U, 1));
    let x = f.bin(BinOp::Sub, U, x, one);
    let v = f.call(0, &[at, x], U);
    let (first, x) = (f.load(U, at, 0), f.arg(1));
    let more = f.bin(BinOp::Add, U, first, x);
    f.store(U, at, 0, more);
    let out = f.arg(0);
    f.copy(out, at, CELLS as u32 * 8);
    let f = f.ret(Some(v));
    let mut g = Fun::new(1, &[U], U);
    let (s, x) = (g.slot(CELLS as u32 * 8, 8), g.arg(0));
    let at = g.at(s);
    let mut sum = g.call(0, &[at, x], U);
    for c in 0..CELLS { let v = g.load(U, at, c as i32 * 8); sum = g.bin(BinOp::Xor, U, sum, v) }
    let fns = [f, g.ret(Some(sum))];
    let args: Vec<Vec<u64>> = (0..5).map(|x| vec![x]).collect();
    let o = Options { overflow_checks: false, passes: !0 };
    compare(&fns, fns[1].sym, &args, o, 20_000).unwrap();
    let f = optimize(&fns[0], &|s| fns.iter().find(|f| f.sym == s), o).func;
    assert!(!f.blocks.iter().flat_map(|b| &b.nodes).any(|&v| matches!(f.node(v).op, Op::Copy { .. } | Op::SlotAddr(_))), "{}", tovi_opt::print(&f));
}

/// `fn(x)` runs `steps` a few times on `r`, where each is a call that reads two of `a`, `b` and `r`. As in `r = r.mul(&b)`, its result
/// goes to a slot of its own first. Returns how many copies are left in each turn.
fn copies_left(steps: &[[usize; 2]]) -> usize {
    let left = copies(steps, false);
    assert_eq!(copies(steps, true), left, "number by number");
    left
}
/// `fn(out, x, a, b)` for `copies` and the like. It writes one number before it reads the others.
/// `tells`: it returns whether both are the same thing. Else it only looks at them, so that a call may get the thing that one was copied from.
fn mixer(tells: bool) -> IrFn {
    let mut f = Fun::new(0, &[Ty::Usize, U, Ty::Usize, Ty::Usize], U);
    f.f.promises.push(Promise { param: 0, size: CELLS as u32 * 8, unique: true, out: true });
    f.f.promises.extend([2, 3].map(|param| Promise { param, size: CELLS as u32 * 8, unique: false, out: false }));
    let (out, x, a, b) = (f.arg(0), f.arg(1), f.arg(2), f.arg(3));
    for c in 0..CELLS as i32 {
        let (p, q) = (f.load(U, a, c * 8), f.load(U, b, (3 - c) * 8));
        let (p, three) = (f.bin(BinOp::Xor, U, p, x), f.c(U, 3));
        let p = f.i(Inst::Bin { op: BinOp::Mul, ty: U, a: p, b: three, trap: false, pos: Pos::default() });
        let v = f.bin(BinOp::Xor, U, p, q);
        f.store(U, out, c * 8, v);
    }
    let v = if tells { let same = f.cmp(CmpOp::Eq, Ty::Usize, a, b); f.i(Inst::Cast { a: same, from: Ty::Bool, to: U }) } else { f.bin(BinOp::Xor, U, x, x) };
    f.ret(Some(v))
}
/// `sum * 5 ^ x`, which depends on the order
fn mix(g: &mut Fun, sum: Value, x: Value) -> Value {
    let five = g.c(U, 5);
    let v = g.i(Inst::Bin { op: BinOp::Mul, ty: U, a: sum, b: five, trap: false, pos: Pos::default() });
    g.bin(BinOp::Xor, U, v, x)
}
fn copies(steps: &[[usize; 2]], numbers: bool) -> usize {
    let f = mixer(true);
    let mut g = Fun::new(1, &[U], U);
    let things = [0; 3].map(|_| g.slot(CELLS as u32 * 8, 8));
    let sum = g.local(U);
    for (k, &s) in things.iter().enumerate() {
        let at = g.at(s);
        for c in 0..CELLS { let (x, n) = (g.arg(0), g.c(U, (k * 100 + c) as u64)); let v = g.bin(BinOp::Xor, U, x, n); g.store(U, at, c as i32 * 8, v) }
    }
    let (i, zero, start) = (g.local(Ty::Usize), g.u(0), g.arg(0));
    g.set(i, zero);
    g.set(sum, start);
    g.jump(0, 1);
    g.head(i, |g| g.u(5), 2, 3);
    for (k, step) in steps.iter().enumerate() {
        let t = g.slot(CELLS as u32 * 8, 8);
        let (to, x) = (g.at(t), g.c(U, k as u64 + 7));
        let [a, b] = step.map(|s| g.at(things[s]));
        let v = g.call(0, &[to, x, a, b], U);
        let (old, two) = (g.get(sum), g.c(U, 2));
        let old = g.i(Inst::Bin { op: BinOp::Mul, ty: U, a: old, b: two, trap: false, pos: Pos::default() });
        let v = g.bin(BinOp::Xor, U, old, v);
        g.set(sum, v);
        let (r, t) = (g.at(things[2]), g.at(t));
        if numbers {
            let list = [0, 1, 2, 3].map(|c| g.load(U, t, c * 8));
            for c in 0..CELLS { g.store(U, r, c as i32 * 8, list[c]) }
        } else { g.copy(r, t, CELLS as u32 * 8) }
    }
    g.next(i, 1);
    let r = g.at(things[2]);
    let mut v = g.get(sum);
    for c in 0..CELLS { let x = g.load(U, r, c as i32 * 8); v = g.bin(BinOp::Xor, U, v, x) }
    let fns = [f, g.ret(Some(v))];
    let args: Vec<Vec<u64>> = (0..5).map(|x| vec![x * 0x1234_5678_9abc]).collect();
    for passes in [!0, !pass::INLINE] { compare(&fns, fns[1].sym, &args, Options { overflow_checks: false, passes }, 20_000).unwrap(); }
    let f = optimize(&fns[1], &|s| fns.iter().find(|f| f.sym == s), Options { overflow_checks: false, passes: !pass::INLINE }).func;
    // What stands before the first call writes the three things.
    let (mut copies, mut stores) = (0, 0);
    let ops = f.blocks.iter().flat_map(|b| &b.nodes).map(|v| f.node(*v).op).skip_while(|op| !matches!(op, Op::Call { .. }));
    for op in ops { match op { Op::Copy { .. } => copies += 1, Op::Store { .. } => stores += 1, _ => {} } }
    assert_eq!(stores % CELLS, 0);
    let all = copies + stores / CELLS;
    // The loop may have been unrolled.
    if f.blocks.iter().enumerate().any(|(b, bl)| bl.term.edges().any(|e| e.to.0 as usize <= b)) { return all }
    assert_eq!(all % 5, 0);
    all / 5
}
#[test]
fn results_that_go_from_call_to_call() {
    let (a, b, r) = (0, 1, 2);
    // Two places take turns.
    assert_eq!(copies_left(&[[r, b], [a, r]]), 0);
    assert_eq!(copies_left(&[[r, r], [r, r]]), 0);
    assert_eq!(copies_left(&[[r, b], [a, r], [r, a]]), 0);
    assert_eq!(copies_left(&[[r, b], [a, r], [r, r], [b, r]]), 0);
    // What is read nowhere is not in the way.
    assert_eq!(copies_left(&[[a, b]]), 0);
    // The function would write what it reads.
    assert_eq!(copies_left(&[[r, b]]), 1);
    assert_eq!(copies_left(&[[r, r]]), 1);
}
/// The numbers of `r` are loaded, then one of `changed` is written, and only then they are stored to `a`. A call that gets `a` must not get `r`.
#[test]
fn a_copy_of_what_was_there_before() {
    for (changed, c) in (0..2).flat_map(|t| (0..CELLS as i32).map(move |c| (t, c))) {
        let f = mixer(false);
        let mut g = Fun::new(1, &[U], U);
        let [a, b, r, t] = [0; 4].map(|_| { let s = g.slot(CELLS as u32 * 8, 8); g.at(s) });
        for (k, at) in [a, b].into_iter().enumerate() {
            for c in 0..CELLS { let (x, n) = (g.arg(0), g.c(U, (k * 100 + c) as u64)); let v = g.bin(BinOp::Xor, U, x, n); g.store(U, at, c as i32 * 8, v) }
        }
        let (x, y) = (g.c(U, 7), g.c(U, 8));
        let mut sum = g.call(0, &[r, x, a, b], U);
        let list = [0, 1, 2, 3].map(|c| g.load(U, r, c * 8));
        g.store(U, [r, a][changed], c * 8, y);
        for c in 0..CELLS { g.store(U, a, c as i32 * 8, list[c]) }
        let v = g.call(0, &[t, y, a, b], U);
        sum = g.bin(BinOp::Xor, U, sum, v);
        for at in [t, r] { for c in 0..CELLS as i32 { let x = g.load(U, at, c * 8); sum = mix(&mut g, sum, x) } }
        let fns = [f, g.ret(Some(sum))];
        for passes in [!0, !pass::INLINE] { compare(&fns, fns[1].sym, &[vec![0], vec![0x1234_5678_9abc]], Options { overflow_checks: false, passes }, 20_000).unwrap(); }
    }
}
/// `a` gets the numbers of `r`, but in another order, as in `P { x: r.y, y: r.x }`. Only in the same order may a call that gets `a` get `r`.
#[test]
fn the_same_numbers_in_another_order() {
    for to in (0..CELLS.pow(CELLS as u32)).map(|k| [k % 4, k / 4 % 4, k / 16 % 4, k / 64]).filter(|to| (0..CELLS).all(|c| to.contains(&c))) {
        let f = mixer(false);
        let mut g = Fun::new(1, &[U], U);
        let [a, b, r, t] = [0; 4].map(|_| { let s = g.slot(CELLS as u32 * 8, 8); g.at(s) });
        for (k, at) in [a, b].into_iter().enumerate() {
            for c in 0..CELLS { let (x, n) = (g.arg(0), g.c(U, (k * 100 + c) as u64)); let v = g.bin(BinOp::Xor, U, x, n); g.store(U, at, c as i32 * 8, v) }
        }
        let (x, y) = (g.c(U, 7), g.c(U, 8));
        let mut sum = g.call(0, &[r, x, a, b], U);
        let list = [0, 1, 2, 3].map(|c| g.load(U, r, c * 8));
        for c in 0..CELLS { g.store(U, a, to[c] as i32 * 8, list[c]) }
        let v = g.call(0, &[t, y, a, b], U);
        sum = g.bin(BinOp::Xor, U, sum, v);
        for at in [t, r] { for c in 0..CELLS as i32 { let x = g.load(U, at, c * 8); sum = mix(&mut g, sum, x) } }
        let fns = [f, g.ret(Some(sum))];
        for passes in [!0, !pass::INLINE] { compare(&fns, fns[1].sym, &[vec![0], vec![0x1234_5678_9abc]], Options { overflow_checks: false, passes }, 20_000).unwrap(); }
        let f = optimize(&fns[1], &|s| fns.iter().find(|f| f.sym == s), Options { overflow_checks: false, passes: !pass::INLINE }).func;
        let given: Vec<_> = f.blocks.iter().flat_map(|b| &b.nodes).filter_map(|v| match f.node(*v).op { Op::Call { args, .. } => Some(f.args(args).to_vec()), _ => None }).collect();
        assert_eq!(given[1][2] == given[0][0], to == [0, 1, 2, 3], "{to:?}\n{}", tovi_opt::print(&f));
    }
}
