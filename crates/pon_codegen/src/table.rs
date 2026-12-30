//! `match` as a jump through a table. The front end makes a tree of comparisons of one number, which
//! everything before this can follow. The code generators replace a tree that does nothing else by
//! one jump: here is what the tree says, and how to find it in `IrFn`. `pon_emit` finds it in its own code.
use pon_ir::*;

const NONE: u32 = u32::MAX;
/// Fewer parts than this are found as fast by comparing: a processor guesses the few comparisons that lead to a part well,
/// and a jump through a table less so. Measured on Apple's processors.
pub const FEW_ARM64: usize = 16;
pub const FEW_X64: usize = 16;
/// To measure it.
pub fn few(n: usize) -> usize { static N: std::sync::OnceLock<Option<usize>> = std::sync::OnceLock::new(); N.get_or_init(|| std::env::var("PON_FEW").ok().and_then(|v| v.parse().ok())).unwrap_or(n) }
pub const MAX_TESTS: usize = 600;
const MAX_WIDTH: u64 = 2048;

/// Whether the lowest `bits` of a number, with `add` added to it, are `op` to `c`.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Test { pub bits: u32, pub add: u64, pub op: CmpOp, pub signed: bool, pub c: u64 }

impl Test {
    pub fn cut(&self, n: u64) -> u64 { n & u64::MAX >> (64 - self.bits) }
    pub fn holds(&self, n: u64) -> bool {
        let sign = if self.signed { 1 << (self.bits - 1) } else { 0 };
        let (n, c) = (self.cut(n.wrapping_add(self.add)) ^ sign, self.cut(self.c) ^ sign);
        match self.op { CmpOp::Eq => n == c, CmpOp::Ne => n != c, CmpOp::Lt => n < c, CmpOp::Le => n <= c, CmpOp::Gt => n > c, CmpOp::Ge => n >= c }
    }
    /// The answer can only change at these numbers.
    pub fn borders(&self, all: &mut Vec<u64>) {
        for n in [0, 1 << (self.bits - 1), self.c, self.c.wrapping_add(1)] { all.push(self.cut(n.wrapping_sub(self.add))) }
    }
}

/// Where `from`, `from + 1` and so on lead to. All other numbers go to `other`.
#[derive(Debug)]
pub struct Plan<E> { pub from: u64, pub to: Vec<E>, pub other: E }

/// `go`: where a number leads to. None if comparing is as good, which it is for fewer than `few` parts.
pub fn plan<E: Copy>(few: usize, bits: u32, borders: &mut Vec<u64>, go: impl Fn(u64) -> E, same: impl Fn(E, E) -> bool) -> Option<Plan<E>> {
    borders.sort_unstable();
    borders.dedup();
    // The numbers are a circle.
    let mut parts: Vec<(u64, E)> = vec![];
    for &n in &*borders {
        let e = go(n);
        if parts.last().is_none_or(|l| !same(l.1, e)) { parts.push((n, e)) }
    }
    let len = parts.len();
    if len < few { return None }
    let cut = |n: u64| n & u64::MAX >> (64 - bits);
    let wide = |i: usize| cut(parts[(i + 1) % len].0.wrapping_sub(parts[i].0));
    let most = (0..len).max_by_key(|&i| wide(i))?;
    let from = parts[(most + 1) % len].0;
    let width = cut(parts[most].0.wrapping_sub(from));
    if width > MAX_WIDTH || width > 10 * len as u64 { return None }
    let mut to = Vec::with_capacity(width as usize);
    for j in 1..len { let i = (most + j) % len; for _ in 0..wide(i) { to.push(parts[i].1) } }
    Some(Plan { from, to, other: parts[most].1 })
}

/// A block that ends with a jump through a table.
pub struct Table {
    pub block: u32,
    /// The instruction that reads the number. Those behind it have no code.
    pub get: u32,
    pub ty: Ty,
    pub plan: Plan<BlockId>,
}
impl Table {
    /// Do numbers at both ends of the type have a place in it? Then the difference from the first must be cut to its bits.
    pub fn is_round(&self) -> bool {
        let bits = self.ty.bits();
        let sign = if self.ty.is_signed() { 1u64 << (bits - 1) } else { 0 };
        let last = u64::MAX >> (64 - bits);
        (self.plan.from ^ sign) > last - (self.plan.to.len() as u64 - 1)
    }
    /// `from` as registers hold it.
    pub fn first(&self) -> u64 {
        match self.ty { Ty::I8 => self.plan.from as i8 as i32 as u32 as u64, Ty::I16 => self.plan.from as i16 as i32 as u32 as u64, _ => self.plan.from }
    }
}

#[derive(Default)]
pub struct Tables {
    pub list: Vec<Table>,
    /// Per block, if there are any: another block's table has taken its place.
    gone: Vec<bool>,
}

/// What the end of a block tests of which local, and where that starts.
fn test(f: &IrFn, b: &Block) -> Option<(Local, u32, Ty, Test)> {
    let Term::Branch { cond, .. } = b.term else { return None };
    let at = |i: u32| if i >= b.start && i < b.end { Some(&f.insts[i as usize]) } else { None };
    if cond.0 + 1 != b.end { return None }
    let &Inst::Cmp { op, ty, a, b: k } = at(cond.0)? else { return None };
    if ty.is_float() || ty == Ty::Bool || k.0 + 1 != cond.0 { return None }
    let &Inst::Const { bits: c, .. } = at(k.0)? else { return None };
    let t = Test { bits: ty.bits(), add: 0, op, signed: ty.is_signed(), c };
    let mut i = k.0.wrapping_sub(1);
    if a.0 != i { return None }
    match *at(i)? {
        Inst::Get(l) if f.locals[l.0 as usize] == ty => return Some((l, i, ty, t)),
        // The difference counts without its sign.
        Inst::Cast { from, to, a } if to == ty && from.bits() == to.bits() && from != Ty::Bool && !from.is_float() && a.0 + 1 == i => i = a.0,
        _ => {}
    }
    // Whether it is between two: the first is taken away.
    let &Inst::Bin { op: BinOp::Sub, ty, a, b, trap: false, .. } = at(i)? else { return None };
    let (&Inst::Get(l), &Inst::Const { bits: from, .. }) = (at(a.0)?, at(b.0)?) else { return None };
    let fits = b.0 + 1 == i && a.0 + 1 == b.0 && f.locals[l.0 as usize] == ty && ty.bits() == t.bits;
    fits.then_some((l, a.0, ty, Test { add: from.wrapping_neg(), ..t }))
}

impl Tables {
    pub fn is_gone(&self, b: usize) -> bool { self.gone.get(b) == Some(&true) }
    /// The table that a block ends with, by its place in `list`, which is in the order of the blocks.
    pub fn at(&self, b: usize) -> Option<usize> { self.list.binary_search_by_key(&(b as u32), |t| t.block).ok() }

    pub fn find(&mut self, f: &IrFn, few: usize) {
        self.list.clear();
        self.gone.clear();
        if f.blocks.len() < few { return }
        let (mut preds, mut place) = (vec![], vec![]);
        for (b, block) in f.blocks.iter().enumerate() {
            // Most branches are no part of a tree.
            let Term::Branch { then, els, .. } = block.term else { continue };
            if self.is_gone(b) { continue }
            let Some((l, get, ty, first)) = test(f, block) else { continue };
            let more = |s: BlockId| test(f, &f.blocks[s.0 as usize]).filter(|t| (t.0, t.1, t.2) == (l, f.blocks[s.0 as usize].start, ty));
            if more(then).or_else(|| more(els)).is_none() { continue }
            if preds.is_empty() {
                preds.resize(f.blocks.len(), 0u32);
                place.resize(f.blocks.len(), NONE);
                preds[0] = 1;
                for x in &f.blocks {
                    match x.term {
                        Term::Jump(t) => preds[t.0 as usize] += 1,
                        Term::Branch { then, els, .. } => { preds[then.0 as usize] += 1; preds[els.0 as usize] += 1 }
                        _ => {}
                    }
                }
            }
            let mut tests = vec![(b as u32, first)];
            let mut i = 0;
            while i < tests.len() && tests.len() < MAX_TESTS {
                let Term::Branch { then, els, .. } = f.blocks[tests[i].0 as usize].term else { unreachable!() };
                for s in [then, els] {
                    if preds[s.0 as usize] != 1 || s.0 as usize == b || place[s.0 as usize] != NONE { continue }
                    let Some((.., t)) = more(s) else { continue };
                    place[s.0 as usize] = tests.len() as u32;
                    tests.push((s.0, t));
                }
                i += 1;
            }
            let mut borders = vec![];
            for (_, t) in &tests { t.borders(&mut borders) }
            let go = |n: u64| {
                let mut i = 0;
                loop {
                    let (b, t) = &tests[i];
                    let Term::Branch { then, els, .. } = f.blocks[*b as usize].term else { unreachable!() };
                    let s = if t.holds(n) { then } else { els };
                    match place[s.0 as usize] { NONE => return s, k => i = k as usize }
                }
            };
            let plan = if tests.len() + 1 < few { None } else { plan(few, ty.bits(), &mut borders, go, |a, b| a == b) };
            for t in &tests[1..] { place[t.0 as usize] = NONE }
            // Then a part of the tree may be one.
            let Some(plan) = plan else { continue };
            self.gone.resize(f.blocks.len(), false);
            for t in &tests[1..] { self.gone[t.0 as usize] = true }
            self.list.push(Table { block: b as u32, get, ty, plan });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A plan leads every number to where the tests lead it, at both ends of the type too.
    #[test]
    fn plans_lead_to_the_same() {
        let (mut x, mut made) = (7u32, 0);
        let mut next = |n: u32| { x = x.wrapping_mul(1664525).wrapping_add(1013904223); (x >> 16) % n };
        for round in 0..4000 {
            let signed = round % 2 == 0;
            let (first, count) = (next(256) as u64, 10 + next(30));
            // One after another, as `match` tries them.
            let tests: Vec<Test> = (0..count).map(|i| {
                let op = [CmpOp::Eq, CmpOp::Eq, CmpOp::Eq, CmpOp::Lt, CmpOp::Ge][next(if round % 3 == 0 { 5 } else { 3 }) as usize];
                let add = if next(9) == 0 { next(256) as u64 } else { 0 };
                Test { bits: 8, add, op, signed, c: first.wrapping_add((i * 2 + next(3)) as u64) }
            }).collect();
            let go = |n: u64| tests.iter().position(|t| t.holds(n)).map_or(99, |i| i % 7);
            let mut borders = vec![];
            for t in &tests { t.borders(&mut borders) }
            let Some(plan) = plan(16, 8, &mut borders, go, |a, b| a == b) else { continue };
            made += 1;
            for n in 0..256u64 {
                let at = (n.wrapping_sub(plan.from) & 255) as usize;
                assert_eq!(*plan.to.get(at).unwrap_or(&plan.other), go(n), "{n} of {plan:?}");
            }
        }
        assert!(made > 1000, "only {made} have a plan");
    }
}
