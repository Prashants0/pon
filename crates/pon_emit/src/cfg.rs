//! The control-flow graph as the back end sees it: small return blocks are
//! copied into their predecessors, then dominators, loops, block frequencies
//! and the order of the blocks in memory are computed. Everything is linear
//! apart from walks up the dominator and loop trees.
use crate::NONE;
use pon_ssa::{Func, Op, Term, Value};

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum End { #[default] Jump, Branch, Ret, Panic, Brk }

#[derive(Clone, Copy, Default, Debug)]
pub struct Blk {
    pub end: End,
    pub succ: [u32; 2],
    /// Value returned by a copied return block, or NONE to use the original's.
    pub ret: u32,
    pub copied: bool,
    pub rpo: u32,
    pub idom: u32,
    /// Preorder number in the dominator tree, and size of the subtree.
    dom: u32,
    dom_size: u32,
    /// Innermost loop, or NONE.
    pub lp: u32,
    pub depth: u32,
    pub freq: f32,
    pub cold: bool,
    pub npred: u32,
    pred_at: u32,
}
#[derive(Clone, Copy, Debug)]
pub struct Loop { pub header: u32, pub parent: u32, pub depth: u32 }

#[derive(Default)]
pub struct Cfg {
    /// The function's own blocks, then return blocks made here.
    pub blocks: Vec<Blk>,
    pub loops: Vec<Loop>,
    /// Reverse postorder.
    pub rpo: Vec<u32>,
    /// Layout order.
    pub order: Vec<u32>,
    preds: Vec<u32>,
    stack: Vec<(u32, u32)>,
    prob: Vec<f32>,
    next: Vec<u32>,
    tail: Vec<u32>,
}

/// Most copies made of one return block.
const MAX_RET_COPIES: usize = 8;

impl Cfg {
    pub fn succs(&self, b: u32) -> &[u32] {
        let x = &self.blocks[b as usize];
        &x.succ[..match x.end { End::Jump => 1, End::Branch => 2, _ => 0 }]
    }
    pub fn preds(&self, b: u32) -> &[u32] {
        let x = &self.blocks[b as usize];
        &self.preds[x.pred_at as usize..(x.pred_at + x.npred) as usize]
    }
    /// Arguments on edge `k` of block `b`.
    pub fn args<'a>(&self, f: &'a Func, b: u32, k: usize) -> &'a [Value] {
        let to = self.blocks[b as usize].succ[k];
        if to as usize >= f.blocks.len() { return &[]; }
        match &f.blocks[b as usize].term {
            Term::Jump(e) => &e.args,
            Term::Branch { then, els, .. } => if k == 0 { &then.args } else { &els.args },
            _ => &[],
        }
    }
    pub fn dominates(&self, a: u32, b: u32) -> bool {
        let (a, b) = (&self.blocks[a as usize], &self.blocks[b as usize]);
        b.dom.wrapping_sub(a.dom) < a.dom_size
    }
    pub fn common_dom(&self, a: u32, b: u32) -> u32 {
        if self.dominates(a, b) { a } else if self.dominates(b, a) { b } else { self.meet(a, b) }
    }
    fn meet(&self, mut a: u32, mut b: u32) -> u32 {
        while a != b {
            if self.blocks[a as usize].rpo > self.blocks[b as usize].rpo { a = self.blocks[a as usize].idom } else { b = self.blocks[b as usize].idom }
        }
        a
    }
    /// The loop directly inside `outer` that contains `l`, or NONE if `l` is `outer`.
    pub fn child_loop(&self, mut l: u32, outer: u32) -> u32 {
        if l == outer { return NONE; }
        while l != NONE && self.loops[l as usize].parent != outer { l = self.loops[l as usize].parent; }
        l
    }

    pub fn build(&mut self, f: &Func) {
        if f.blocks.len() == 1 && !matches!(f.blocks[0].term, Term::Jump(_) | Term::Branch { .. }) {
            let end = match f.blocks[0].term {
                Term::Return(_) => End::Ret,
                Term::Panic { .. } => End::Panic,
                _ => End::Brk,
            };
            self.blocks.clear();
            self.blocks.push(Blk {
                end, succ: [0, 0], ret: NONE, copied: false, rpo: 0, idom: 0,
                dom: 0, dom_size: 1, lp: NONE, depth: 0, freq: 1.0, cold: false, npred: 0, pred_at: 0,
            });
            self.loops.clear();
            self.preds.clear();
            self.rpo.clear(); self.rpo.push(0);
            self.order.clear(); self.order.push(0);
            return;
        }
        self.graph(f);
        self.order_blocks(false);
        self.dominators();
        self.find_loops();
        self.frequencies(f);
        self.order_blocks(true);
        self.layout();
    }

    fn graph(&mut self, f: &Func) {
        self.blocks.clear();
        for b in &f.blocks {
            let mut x = Blk { ret: NONE, rpo: NONE, idom: NONE, lp: NONE, ..Blk::default() };
            match &b.term {
                Term::Jump(e) => x.succ[0] = e.to.0,
                Term::Branch { then, els, .. } => { x.end = End::Branch; x.succ = [then.to.0, els.to.0]; }
                Term::Return(_) => x.end = End::Ret,
                Term::Panic { .. } => x.end = End::Panic,
                Term::Unreachable => x.end = End::Brk,
            }
            self.blocks.push(x);
        }
        self.link();
        for r in 1..f.blocks.len() {
            let bl = &f.blocks[r];
            let Term::Return(v) = bl.term else { continue };
            if !bl.nodes.is_empty() || self.blocks[r].npred as usize > MAX_RET_COPIES { continue; }
            if self.blocks[r].npred == 1 && self.blocks[self.preds(r as u32)[0] as usize].end != End::Jump { continue; }
            let at = self.blocks[r].pred_at as usize;
            for i in at..at + self.blocks[r].npred as usize {
                let p = self.preds[i];
                for k in 0..2 {
                    if k >= self.succs(p).len() || self.blocks[p as usize].succ[k] != r as u32 { continue; }
                    let args = self.args(f, p, k);
                    let v = v.map_or(NONE, |v| bl.params.iter().position(|&q| q == v).map_or(v.0, |i| args[i].0));
                    if self.blocks[p as usize].end == End::Jump {
                        let x = &mut self.blocks[p as usize];
                        (x.end, x.ret, x.copied) = (End::Ret, v, true);
                        break;
                    }
                    self.blocks[p as usize].succ[k] = self.blocks.len() as u32;
                    self.blocks.push(Blk { end: End::Ret, ret: v, copied: true, rpo: NONE, idom: NONE, lp: NONE, ..Blk::default() });
                }
            }
        }
        self.link();
    }

    fn link(&mut self) {
        let n = self.blocks.len();
        for b in &mut self.blocks { b.npred = 0; }
        for b in 0..n { for k in 0..self.succs(b as u32).len() { let s = self.blocks[b].succ[k]; self.blocks[s as usize].npred += 1; } }
        let mut at = 0;
        for b in &mut self.blocks { b.pred_at = at; at += b.npred; b.npred = 0; }
        self.preds.clear();
        self.preds.resize(at as usize, 0);
        for b in 0..n {
            for k in 0..self.succs(b as u32).len() {
                let s = self.blocks[b].succ[k] as usize;
                let s = &mut self.blocks[s];
                let at = s.pred_at + s.npred;
                s.npred += 1;
                self.preds[at as usize] = b as u32;
            }
        }
    }

    /// Reverse postorder. With `placed`, the successor that should follow a
    /// block in memory is visited last, which puts it first.
    fn order_blocks(&mut self, placed: bool) {
        for b in &mut self.blocks { b.rpo = NONE; }
        self.rpo.clear();
        self.stack.clear();
        self.stack.push((0, 0));
        self.blocks[0].rpo = 0;
        while let Some(&mut (b, ref mut k)) = self.stack.last_mut() {
            let i = *k as usize;
            *k += 1;
            let succ = self.succs(b);
            if i >= succ.len() {
                self.rpo.push(b);
                self.stack.pop();
                continue;
            }
            // By default the first successor follows, so visit the second first.
            let mut s = succ[succ.len() - 1 - i];
            if placed && succ.len() == 2 && self.stays(b, succ[1]) > self.stays(b, succ[0]) { s = succ[i]; }
            if self.blocks[s as usize].rpo == NONE {
                self.blocks[s as usize].rpo = 0;
                self.stack.push((s, 0));
            }
        }
        self.rpo.reverse();
        for (i, &b) in self.rpo.iter().enumerate() { self.blocks[b as usize].rpo = i as u32; }
        if !placed && self.rpo.len() != self.blocks.len() {
            // A return block lost all its predecessors.
            for b in 0..self.blocks.len() {
                if self.blocks[b].rpo == NONE { self.blocks[b].end = End::Brk; }
            }
        }
    }

    /// How much sense it makes for `s` to follow `b` directly.
    fn stays(&self, b: u32, s: u32) -> u32 {
        let (x, y) = (&self.blocks[b as usize], &self.blocks[s as usize]);
        if y.cold { return 0; }
        1 + (y.depth >= x.depth) as u32
    }

    fn dominators(&mut self) {
        self.blocks[0].idom = 0;
        let mut changed = true;
        let mut first = true;
        while changed {
            changed = false;
            let mut skipped = false;
            for i in 1..self.rpo.len() {
                let b = self.rpo[i];
                let mut new = NONE;
                for j in 0..self.blocks[b as usize].npred {
                    let p = self.preds[(self.blocks[b as usize].pred_at + j) as usize];
                    if self.blocks[p as usize].idom == NONE { skipped = true; continue; }
                    new = if new == NONE { p } else { self.meet(p, new) };
                }
                if self.blocks[b as usize].idom != new { self.blocks[b as usize].idom = new; changed = true; }
            }
            if first && !skipped { break; }
            first = false;
        }
        for &b in &self.rpo { self.blocks[b as usize].dom_size = 1; }
        for &b in self.rpo[1..].iter().rev() {
            let x = self.blocks[b as usize];
            self.blocks[x.idom as usize].dom_size += x.dom_size;
        }
        // Children take their numbers from the end of the parent's range.
        self.next.clear();
        self.next.extend(self.blocks.iter().map(|b| b.dom_size));
        self.blocks[0].dom = 0;
        for &b in &self.rpo[1..] {
            let x = self.blocks[b as usize];
            let left = &mut self.next[x.idom as usize];
            *left -= x.dom_size;
            self.blocks[b as usize].dom = self.blocks[x.idom as usize].dom + *left;
        }
    }

    fn find_loops(&mut self) {
        self.loops.clear();
        for i in (0..self.rpo.len()).rev() {
            let h = self.rpo[i];
            self.stack.clear();
            for &p in &self.preds[self.blocks[h as usize].pred_at as usize..][..self.blocks[h as usize].npred as usize] {
                if self.blocks[p as usize].rpo >= i as u32 && self.dominates(h, p) { self.stack.push((p, 0)); }
            }
            if self.stack.is_empty() { continue; }
            let l = self.loops.len() as u32;
            self.loops.push(Loop { header: h, parent: NONE, depth: 0 });
            while let Some((b, _)) = self.stack.pop() {
                let mut from = b;
                if self.blocks[b as usize].lp == NONE {
                    self.blocks[b as usize].lp = l;
                } else {
                    let mut o = self.blocks[b as usize].lp;
                    while self.loops[o as usize].parent != NONE { o = self.loops[o as usize].parent; }
                    if o == l { continue; }
                    self.loops[o as usize].parent = l;
                    from = self.loops[o as usize].header;
                }
                if from == h { continue; }
                for j in 0..self.blocks[from as usize].npred {
                    self.stack.push((self.preds[(self.blocks[from as usize].pred_at + j) as usize], 0));
                }
            }
            if self.blocks[h as usize].lp == NONE { self.blocks[h as usize].lp = l; }
        }
        for l in (0..self.loops.len()).rev() {
            let p = self.loops[l].parent;
            self.loops[l].depth = if p == NONE { 1 } else { self.loops[p as usize].depth + 1 };
        }
        for b in &mut self.blocks { b.depth = if b.lp == NONE { 0 } else { self.loops[b.lp as usize].depth }; }
    }

    /// `if .. { .. }`, from `at` to `back`, in which memory is reallocated: a list grows, which
    /// happens less and less often as it gets longer. Those blocks are as cold as a panic.
    fn growth(&mut self, f: &Func, at: u32, back: u32) -> bool {
        let (mut path, mut b, mut grows) = ([at; 4], at, false);
        for n in 0..path.len() {
            let x = self.blocks[b as usize];
            if x.npred != 1 || x.cold || x.copied { return false; }
            path[n] = b;
            grows |= f.blocks[b as usize].nodes.iter().any(|&v| matches!(f.node(v).op, Op::CallC { f: pon_ir::CFn::Realloc, .. }));
            b = match *self.succs(b) {
                [s] => s,
                [s, o] if self.blocks[o as usize].cold => s,
                [o, s] if self.blocks[o as usize].cold => s,
                _ => return false,
            };
            if b == back {
                if grows { for &b in &path[..=n] { self.blocks[b as usize].cold = true; } }
                return grows;
            }
        }
        false
    }

    /// What is only reached after a panic, with the loops in it.
    fn after_panics(&mut self, f: &Func) {
        let pad = |x: &Blk, p: u32| x.end == End::Branch && matches!(f.blocks[p as usize].term, Term::Branch { cond, .. } if matches!(f.node(cond).op, Op::CallC { f: pon_ir::CFn::Landing, .. }));
        for i in 1..self.rpo.len() {
            let b = self.rpo[i];
            let cold = self.preds(b).iter().filter(|&&p| self.blocks[p as usize].rpo < i as u32).all(|&p| {
                let x = &self.blocks[p as usize];
                x.cold || x.succ[1] != b && pad(x, p)
            });
            self.blocks[b as usize].cold = cold;
        }
    }

    fn frequencies(&mut self, f: &Func) {
        if pon_ir::cleanup() { self.after_panics(f) }
        for i in (0..self.rpo.len()).rev() {
            let b = self.rpo[i];
            if self.blocks[b as usize].cold { continue; }
            self.blocks[b as usize].cold = match self.blocks[b as usize].end {
                End::Panic | End::Brk => b != 0,
                End::Ret => false,
                _ => b != 0 && self.succs(b).iter().all(|&s| self.blocks[s as usize].rpo > i as u32 && self.blocks[s as usize].cold),
            };
            if let &[x, y] = self.succs(b) { if !self.growth(f, x, y) { self.growth(f, y, x); } }
        }
        self.prob.clear();
        self.prob.resize(self.blocks.len(), 0.0);
        self.prob[0] = 1.0;
        for i in 0..self.rpo.len() {
            let b = self.rpo[i];
            let x = self.blocks[b as usize];
            let p = self.prob[b as usize].min(1.0);
            let scale = [1.0, 10.0, 100.0, 1e3, 1e4, 1e5, 1e6][x.depth.min(6) as usize];
            self.blocks[b as usize].freq = if x.cold { 1e-3 } else { (p * scale).max(1e-3) };
            let share = |me: u32, other: u32| {
                let (me, other) = (&self.blocks[me as usize], &self.blocks[other as usize]);
                if me.cold { 0.0 } else if other.cold || other.depth != me.depth && x.depth > me.depth.min(other.depth) { p } else { p * 0.5 }
            };
            let add = match x.end { End::Jump => [p, 0.0], End::Branch => [share(x.succ[0], x.succ[1]), share(x.succ[1], x.succ[0])], _ => continue };
            for k in 0..self.succs(b).len() {
                let s = x.succ[k] as usize;
                if self.blocks[s].rpo > i as u32 { self.prob[s] += add[k]; }
            }
        }
    }

    /// Reverse postorder, but with loops in one piece, cold blocks last, and
    /// loops turned so that a conditional branch closes them where possible.
    fn layout(&mut self) {
        // Linked list of blocks; each loop knows its last block.
        self.next.clear();
        self.next.resize(self.blocks.len(), NONE);
        let root = self.loops.len();
        self.tail.clear();
        self.tail.resize(root + 1, NONE);
        for i in 0..self.rpo.len() {
            let b = self.rpo[i];
            if self.blocks[b as usize].cold { continue; }
            let mut l = self.blocks[b as usize].lp;
            let slot = |l: u32| if l == NONE { root } else { l as usize };
            while self.tail[slot(l)] == NONE && l != NONE { l = self.loops[l as usize].parent; }
            let after = self.tail[slot(l)];
            if after != NONE {
                self.next[b as usize] = self.next[after as usize];
                self.next[after as usize] = b;
            }
            let mut m = self.blocks[b as usize].lp;
            loop {
                let t = &mut self.tail[slot(m)];
                if *t == NONE || *t == after { *t = b; }
                if m == NONE { break; }
                m = self.loops[m as usize].parent;
            }
        }
        self.order.clear();
        let mut b = 0;
        while b != NONE { self.order.push(b); b = self.next[b as usize]; }
        self.rotate();
        let cold = self.rpo.iter().copied().filter(|&b| self.blocks[b as usize].cold);
        self.order.extend(cold);
    }

    fn rotate(&mut self) {
        // Position of each block, reusing `next`.
        for (i, &b) in self.order.iter().enumerate() { self.next[b as usize] = i as u32; }
        for l in 0..self.loops.len() {
            let h = self.loops[l].header;
            let s = self.next[h as usize] as usize;
            if s == 0 || self.blocks[h as usize].cold { continue; }
            // Only innermost loops, or whole segments that start at the header.
            let inside = |c: &Cfg, b: u32| {
                let mut m = c.blocks[b as usize].lp;
                while m != NONE && m != l as u32 { m = c.loops[m as usize].parent; }
                m != NONE
            };
            let mut e = s;
            while e < self.order.len() && inside(self, self.order[e]) { e += 1; }
            if e - s < 2 { continue; }
            let last = &self.blocks[self.order[e - 1] as usize];
            if last.end != End::Jump || last.succ[0] != h { continue; }
            // The exit test nearest the top, as that is where most loops have it.
            for k in s..e - 1 {
                let x = &self.blocks[self.order[k] as usize];
                if x.end != End::Branch || x.depth != self.loops[l].depth { continue; }
                let y = self.order[k + 1];
                let out = if x.succ[0] == y { x.succ[1] } else if x.succ[1] == y { x.succ[0] } else { continue };
                if inside(self, out) || self.blocks[out as usize].cold { continue; }
                self.order[s..e].rotate_left(k + 1 - s);
                for i in s..e { self.next[self.order[i] as usize] = i as u32; }
                break;
            }
        }
    }
}

/// Whether a node can be left out, and prints be moved down past it. All but
/// Loads can also be moved down or repeated themselves.
pub fn pure(f: &Func, v: Value) -> bool {
    match f.node(v).op {
        Op::Bin { op: pon_ir::BinOp::Shl | pon_ir::BinOp::Shr, b, trap: true, .. } =>
            matches!(f.node(b).op, Op::Const(c) if c < f.ty(v).bits() as u64),
        op => !op.has_effect(f.ty(v)),
    }
}
