//! Results put together in slots, copied on, given to other functions to fill, and returned
//! early: random functions of which each may call those before it. Only what was written on
//! every way is read, as the front end sees to it.
mod common;
use common::{build::Fun, compare, random::Rng};
use pon_ir::*;
use pon_opt::{Options, optimize, pass};
use pon_ssa::Op;

// Not U64, which text code may read at any address: here a wrong place must be noticed.
const U: Ty = Ty::Usize;
/// 8-byte numbers in a result. Slots have more or fewer.
const CELLS: usize = 4;
type Cells = Vec<bool>;

/// Makes `fn(out, x) -> U64`.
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
    fn address(&mut self, o: usize) -> Value { if o == self.slots.len() { self.f.arg(0) } else { self.f.at(self.slots[o]) } }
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
        for r in &mut self.ready { r.fill(true) }
    }
    /// Returns whether control goes on after them.
    fn statements(&mut self, most: usize, nest: u32) -> bool {
        for _ in 0..1 + self.r.below(most) {
            let (o, result) = (self.r.below(self.slots.len() + 1), self.slots.len());
            match self.r.below(14) {
                0 | 1 => {
                    let (at, c) = (self.address(o), self.r.below(self.ready[o].len()));
                    let v = if self.r.one_in(2) { self.f.get(self.sum) } else { self.f.c(U, self.r.next()) };
                    self.f.store(U, at, c as i32 * 8, v);
                    self.ready[o][c] = true;
                }
                2..5 => {
                    let list: Vec<usize> = (0..self.ready[o].len()).filter(|&c| self.ready[o][c]).collect();
                    if list.is_empty() { continue }
                    let (at, c) = (self.address(o), self.r.pick(&list));
                    let v = self.f.load(U, at, c as i32 * 8);
                    self.add(v);
                }
                5..8 => {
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
                8..10 if !self.others.is_empty() => {
                    let k = self.r.below(self.others.len());
                    let mut new = self.ready[o].clone();
                    if new.len() < CELLS { continue }
                    let first = self.r.below(new.len() - CELLS + 1);
                    new[first..first + CELLS].copy_from_slice(&self.others[k]);
                    if !self.becomes(o, new) { continue }
                    let (at, off) = (self.address(o), self.f.u(first as u64 * 8));
                    let (at, x) = (self.f.bin(BinOp::Add, Ty::Usize, at, off), self.f.get(self.sum));
                    let v = self.f.call(k as u32, &[at, x], U);
                    self.add(v);
                }
                10 | 11 if nest > 0 => {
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
                12 if nest > 0 => {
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
    let mut f = Fun::new(sym, &[Ty::Usize, U], U);
    f.f.promises.push(Promise { param: 0, size: CELLS as u32 * 8, unique: true, out: true });
    let mut none: Vec<Cells> = (0..1 + r.below(4)).map(|_| vec![false; r.pick(&[1, 2, 2, 3, 4, 4, 6])]).collect();
    let slots: Vec<SlotId> = none.iter().map(|n| f.slot(n.len() as u32 * 8, 8)).collect();
    none.push(vec![false; CELLS]);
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
        let mut sum = f.call(fns.len() as u32 - 1, &[at, x], U);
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
    assert!(!f.blocks.iter().flat_map(|b| &b.nodes).any(|&v| matches!(f.node(v).op, Op::Copy { .. } | Op::SlotAddr(_))), "{}", pon_opt::print(&f));
}
