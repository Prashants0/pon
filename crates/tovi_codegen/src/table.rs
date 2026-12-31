//! `match` as a jump through a table. The front end makes a tree of comparisons of one number, which
//! everything before this can follow. The code generators replace a tree that does nothing else by
//! one jump: here is how to find it in `IrFn`. `tovi_emit` finds it in its own code.
use tovi_ir::table::{Plan, Test, Tree, is_sparse, plan};
use tovi_ir::*;

const NONE: u32 = u32::MAX;
/// Fewer parts than this are found as fast by comparing: a processor guesses the few comparisons that lead to a part well,
/// and a jump through a table less so. Measured with code in random and in regular order, on an Apple M4, a Neoverse N2
/// and a Xeon 6975P.
pub const FEW_ARM64: usize = 12;
pub const FEW_X64: usize = 8;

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

/// Where a block that does nothing but jump leads to. The front end makes one for numbers on one side of all others.
fn end(f: &IrFn, b: BlockId) -> BlockId {
    match f.blocks[b.0 as usize] { Block { start, end, term: Term::Jump(to), .. } if start == end => to, _ => b }
}

impl Tables {
    pub fn is_gone(&self, b: usize) -> bool { self.gone.get(b) == Some(&true) }
    /// The table that a block ends with, by its place in `list`, which is in the order of the blocks.
    pub fn at(&self, b: usize) -> Option<usize> { self.list.binary_search_by_key(&(b as u32), |t| t.block).ok() }

    pub fn find(&mut self, f: &IrFn, few: usize) {
        self.list.clear();
        self.gone.clear();
        if f.blocks.len() < few { return }
        let (mut preds, mut place, mut as_bad, mut tree) = (vec![], vec![], vec![], Tree::default());
        for (b, block) in f.blocks.iter().enumerate() {
            // Most branches are no part of a tree.
            let Term::Branch { then, els, .. } = block.term else { continue };
            if self.is_gone(b) || as_bad.get(b) == Some(&true) { continue }
            let Some((l, get, ty, first)) = test(f, block) else { continue };
            let more = |s: BlockId| test(f, &f.blocks[s.0 as usize]).filter(|t| (t.0, t.1, t.2) == (l, f.blocks[s.0 as usize].start, ty));
            if more(then).or_else(|| more(els)).is_none() { continue }
            if preds.is_empty() {
                preds.resize(f.blocks.len(), 0u32);
                place.resize(f.blocks.len(), NONE);
                as_bad.resize(f.blocks.len(), false);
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
            tree.root();
            let mut i = 0;
            while i < tests.len() {
                if !tree.goes_on(i) { i += 1; continue }
                let Term::Branch { then, els, .. } = f.blocks[tests[i].0 as usize].term else { unreachable!() };
                for s in [then, els] {
                    if preds[s.0 as usize] != 1 || s.0 as usize == b || place[s.0 as usize] != NONE { continue }
                    let Some((.., t)) = more(s) else { continue };
                    place[s.0 as usize] = tests.len() as u32;
                    tests.push((s.0, t));
                    tree.add(i);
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
            let plan = if tests.len() + 1 < few { None } else { plan(few, ty.bits(), &mut borders, go, |a, b| end(f, a) == end(f, b)) };
            for t in &tests[1..] { place[t.0 as usize] = NONE }
            // Then a part of the tree may be one.
            let Some(plan) = plan else {
                let sparse = tests.len() + 1 < few || is_sparse(few, ty.bits(), &borders);
                for i in tree.as_bad(sparse) {  as_bad[tests[i].0 as usize] = true }
                continue;
            };
            self.gone.resize(f.blocks.len(), false);
            for t in &tests[1..] { self.gone[t.0 as usize] = true }
            self.list.push(Table { block: b as u32, get, ty, plan });
        }
    }
}
