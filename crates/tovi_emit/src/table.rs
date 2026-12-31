//! `match` as a jump through a table, see `tovi_ir::table`. Here registers are known: a tree that only
//! compares and moves nothing is replaced by one jump, and its blocks other than the first have no code.
use crate::NONE;
use crate::cfg::{Cfg, End};
use crate::enc::*;
use crate::isel::{Isel, K, Mi, Span};
use crate::ra::{Ra, SLOT};
use crate::x64::XOp;
use tovi_ir::table::{Plan, Test, Tree, is_sparse, plan};
use tovi_ir::{BinOp, CmpOp};

/// Fewer parts than this are found as fast by comparing, as in debug, where the comparisons are slower.
const FEW_ARM64: usize = 16;
const FEW_X64: usize = 12;

/// An edge: `k` of block `b`.
pub type Edge = (u32, usize);

pub struct Table {
    /// The number, a virtual register, and how many bits of it count.
    pub v: u32,
    pub bits: u32,
    pub plan: Plan<Edge>,
    /// Instructions of the first block from here on are not needed any more.
    pub cut: u32,
}

/// The test at the end of a block, whether it is true for successor 0. Then its virtual register, the first instruction
/// that only sets flags or branches, and where all of it starts.
fn test(is: &Isel, s: Span) -> Option<(Test, u32, u32, u32)> { if is.x64_ops.is_empty() { arm(is, s) } else { x64(is, s) } }

fn arm(is: &Isel, s: Span) -> Option<(Test, u32, u32, u32)> {
    let at = |i: u32| if i > s.start { Some(&is.code[i as usize - 1]) } else { None };
    let imm = |m: &Mi| if m.enc >> 22 & 1 == 0 { (m.enc >> 10 & 0xFFF) as u64 } else { ((m.enc >> 10 & 0xFFF) as u64) << 12 };
    let last = at(s.end)?;
    if last.k != K::Branch { return None; }
    let (mut t, mut v, cut) = if last.a != NONE {
        let (op, signed) = match last.enc & 0x7F00_0000 {
            0x3400_0000 => (CmpOp::Eq, false),
            0x3500_0000 => (CmpOp::Ne, false),
            // The highest bit of 32 or 64.
            0x3600_0000 if last.enc >> 19 & 31 == 31 => (CmpOp::Ge, true),
            0x3700_0000 if last.enc >> 19 & 31 == 31 => (CmpOp::Lt, true),
            _ => return None,
        };
        (Test { bits: 32 << (last.enc >> 31), add: 0, op, signed, c: 0 }, last.a, s.end - 1)
    } else {
        let m = at(s.end - 1)?;
        if m.k != K::Op || m.d != NONE || m.b != NONE || m.a == NONE || m.c != NONE { return None; }
        let c = match m.enc & 0x7F00_0000 { 0x7100_0000 => imm(m), 0x3100_0000 if imm(m) != 0 => imm(m).wrapping_neg(), _ => return None };
        let (op, signed) = match last.enc & 15 {
            EQ => (CmpOp::Eq, false), NE => (CmpOp::Ne, false),
            HS => (CmpOp::Ge, false), LO => (CmpOp::Lt, false), HI => (CmpOp::Gt, false), LS => (CmpOp::Le, false),
            GE => (CmpOp::Ge, true), LT => (CmpOp::Lt, true), GT => (CmpOp::Gt, true), LE => (CmpOp::Le, true),
            _ => return None,
        };
        (Test { bits: 32 << (m.enc >> 31), add: 0, op, signed, c }, m.a, s.end - 2)
    };
    let mut from = cut;
    // A number from which something is taken away first, to see whether it is between two.
    if let Some(m) = at(from) && m.k == K::Op && m.d == v && m.a != NONE && m.b == NONE && m.c == NONE && 32 << (m.enc >> 31) == t.bits {
        let add = match m.enc & 0x7F00_0000 { 0x5100_0000 => Some(imm(m).wrapping_neg()), 0x1100_0000 => Some(imm(m)), _ => None };
        if let Some(add) = add { (v, t.add) = (m.a, add); from -= 1; }
    }
    Some((t, v, cut, from))
}

fn x64(is: &Isel, s: Span) -> Option<(Test, u32, u32, u32)> {
    if s.end == s.start { return None; }
    let last = &is.code[s.end as usize - 1];
    if last.k != K::Branch || last.enc == NONE { return None; }
    let XOp::BranchCmpImm { op, ty, imm } = is.x64_ops[last.enc as usize] else { return None };
    if ty.is_float() || ty.size() == 0 { return None; }
    // Of a byte no more is compared, all others by 32 or 64 bits.
    let bits = |ty: tovi_ir::Ty| match ty.size() { 1 => 8, 8 => 64, _ => 32 };
    let mut t = Test { bits: bits(ty), add: 0, op, signed: ty.is_signed(), c: imm as i64 as u64 };
    let (mut v, cut) = (last.a, s.end - 1);
    let mut from = cut;
    if cut > s.start && let m = &is.code[cut as usize - 1] && m.k == K::Op && m.d == v && m.a != NONE
        && let XOp::IntBinImm { op: op @ (BinOp::Add | BinOp::Sub), ty, imm, trap: None } = is.x64_ops[m.enc as usize] && bits(ty) == t.bits && ty.size() != 2 {
        let imm = imm as i64 as u64;
        (v, t.add) = (m.a, if op == BinOp::Add { imm } else { imm.wrapping_neg() });
        from -= 1;
    }
    Some((t, v, cut, from))
}

#[derive(Default)]
pub struct Tables {
    /// Per block: the table it ends with, or NONE.
    pub at: Vec<u32>,
    /// Per block: another block's table has taken its place.
    pub gone: Vec<bool>,
    pub list: Vec<Table>,
    tests: Vec<(u32, Test)>,
    /// Per block: its place in `tests`.
    test_of: Vec<u32>,
    tree: Tree,
    /// Per block: a table that starts there was looked for with one before it.
    as_bad: Vec<bool>,
    borders: Vec<u64>,
    reads: Vec<u32>,
    /// See `FEW_ARM64`.
    few: usize,
}

impl Tables {
    /// `moves`: those of an edge. `keep`: a block that must stay.
    pub fn find(&mut self, cfg: &Cfg, is: &Isel, ra: &Ra, keep: Option<u32>, none: bool, moves: impl Fn(Edge) -> (u32, u32)) {
        let n = cfg.blocks.len();
        self.at.clear();
        self.at.resize(n, NONE);
        self.gone.clear();
        self.gone.resize(n, false);
        self.list.clear();
        self.reads.clear();
        self.few = if is.x64_ops.is_empty() { FEW_ARM64 } else { FEW_X64 };
        if none || cfg.rpo.len() < self.few { return; }
        self.test_of.clear();
        self.test_of.resize(n, NONE);
        self.as_bad.clear();
        self.as_bad.resize(n, false);
        for &b in &cfg.rpo {
            if cfg.blocks[b as usize].end != End::Branch || self.gone[b as usize] || self.as_bad[b as usize] { continue; }
            self.tree(cfg, is, ra, keep, &moves, b);
        }
    }

    fn tree(&mut self, cfg: &Cfg, is: &Isel, ra: &Ra, keep: Option<u32>, moves: &impl Fn(Edge) -> (u32, u32), root: u32) {
        let Some((mut first, mut v, mut cut, from)) = test(is, is.spans[root as usize]) else { return };
        self.tests.clear();
        // The first block may compute something from the number it compares, which others need.
        if first.add != 0 {
            if !(0..2).any(|k| self.belongs(cfg, is, ra, keep, moves, (root, k), first.bits, v)) { (v, first.add) = (is.code[from as usize].d, 0); }
            else if self.is_private(is, from) && self.is_still(ra, from + 1, cut + 1) { cut = from; }
        }
        self.tests.push((root, first));
        self.tree.root();
        let mut i = 0;
        while i < self.tests.len() {
            if !self.tree.goes_on(i) { i += 1; continue; }
            let b = self.tests[i].0;
            for k in 0..2 {
                if !self.belongs(cfg, is, ra, keep, moves, (b, k), first.bits, v) { continue; }
                let s = cfg.blocks[b as usize].succ[k];
                self.test_of[s as usize] = self.tests.len() as u32;
                self.tests.push((s, test(is, is.spans[s as usize]).unwrap().0));
                self.tree.add(i);
            }
            i += 1;
        }
        if self.tests.len() + 1 < self.few { self.forget(); return; }
        // It is needed further on, so it is somewhere. Only x86-64 has room to load it.
        if is.x64_ops.is_empty() && ra.at(v, is.spans[root as usize].end * 2 - 1) >= SLOT { self.forget(); return; }
        // Which numbers lead where.
        let to = |e: Edge| cfg.blocks[e.0 as usize].succ[e.1];
        let does = |e: Edge| { let (from, to) = moves(e); ra.edge_moves[from as usize..to as usize].iter().map(|m| (m.src, m.dst, m.c)) };
        let go = |n: u64| {
            let mut at = 0;
            loop {
                let (b, t) = self.tests[at];
                let k = !t.holds(n) as usize;
                match self.test_of[cfg.blocks[b as usize].succ[k] as usize] { NONE => break (b, k), next => at = next as usize }
            }
        };
        self.borders.clear();
        for (_, t) in &self.tests { t.borders(&mut self.borders); }
        let mut borders = std::mem::take(&mut self.borders);
        let plan = plan(self.few, first.bits, &mut borders, go, |a, b| a == b || to(a) == to(b) && does(a).eq(does(b)));
        self.borders = borders;
        self.forget();
        // If it is None, a part of the tree may still be one.
        let Some(plan) = plan else {
            for i in self.tree.as_bad(is_sparse(self.few, first.bits, &self.borders)) { self.as_bad[self.tests[i].0 as usize] = true; }
            return;
        };
        for &(b, _) in &self.tests[1..] { self.gone[b as usize] = true; }
        self.at[root as usize] = self.list.len() as u32;
        self.list.push(Table { v, bits: first.bits, plan, cut });
    }

    fn forget(&mut self) { for &(b, _) in &self.tests { self.test_of[b as usize] = NONE; } }

    /// Does no value change its place just before one of these instructions?
    fn is_still(&self, ra: &Ra, from: u32, to: u32) -> bool {
        let i = ra.moves.partition_point(|m| m.key < from * 2);
        ra.moves.get(i).is_none_or(|m| m.key >= to * 2)
    }
    /// Does only the test need the difference that the instruction `i` computes?
    fn is_private(&mut self, is: &Isel, i: u32) -> bool {
        if self.reads.is_empty() {
            self.reads.resize(is.vregs.len(), 0);
            for i in 0..is.code.len() as u32 { crate::ra::each_use(is, i, |v| self.reads[v as usize] += 1); }
            for (_, a) in &is.edge_moves { if a.v != NONE { self.reads[a.v as usize] += 1; } }
        }
        self.reads[is.code[i as usize].d as usize] == 1
    }

    /// Whether an edge leads to another test of the same number that does nothing else.
    fn belongs(&mut self, cfg: &Cfg, is: &Isel, ra: &Ra, keep: Option<u32>, moves: &impl Fn(Edge) -> (u32, u32), e: Edge, bits: u32, v: u32) -> bool {
        let b = cfg.blocks[e.0 as usize].succ[e.1];
        let s = is.spans[b as usize];
        if keep == Some(b) || cfg.blocks[b as usize].end != End::Branch || b == cfg.rpo[0] || cfg.preds(b) != [e.0] || moves(e).0 != moves(e).1 { return false; }
        if self.test_of[b as usize] != NONE { return false; }
        let Some((t, of, _, from)) = test(is, s) else { return false };
        if from != s.start || (of, t.bits) != (v, bits) { return false; }
        if t.add != 0 && !self.is_private(is, from) { return false; }
        self.is_still(ra, s.start, s.end)
    }
}
