//! Control-flow analysis and block ordering, shared by the passes.
use tovi_ssa::{Block, BlockId, Edge, Func, Op, Term, Value};
use std::cell::RefCell;

const POOL_CAP: usize = 65536;

#[derive(Default)]
struct CfgPool {
    preds: Vec<(Vec<u32>, Vec<u32>)>,
    dom: Vec<(Vec<u32>, Vec<u32>, Vec<u32>, Vec<u32>, Vec<u32>)>,
    loops: Vec<(Vec<u32>, Vec<u32>, Vec<u32>, Vec<u32>)>,
    work: Vec<u32>,
    replacements: Vec<Value>,
    place: Vec<u32>,
    joins: Joins,
    rpo_seen: Vec<bool>,
    rpo_out: Vec<u32>,
    rpo_stack: Vec<(u32, u32)>,
    fin_cold: Vec<bool>,
    fin_wait: Vec<u32>,
    fin_top: Vec<u32>,
    fin_below: Vec<u32>,
    fin_order: Vec<u32>,
    fin_new: Vec<Value>,
}

thread_local! {
    static CFG_POOL: RefCell<CfgPool> = RefCell::new(CfgPool::default());
}

pub const NONE: u32 = u32::MAX;

/// An edge is named by `source block * 2 + side`, where a jump and the `then`
/// side of a branch are side 0.
pub fn edge(f: &Func, id: u32) -> &Edge {
    match (&f.blocks[id as usize / 2].term, id % 2) {
        (Term::Jump(e), 0) | (Term::Branch { then: e, .. }, 0) | (Term::Branch { els: e, .. }, 1) => e,
        _ => unreachable!("no such edge"),
    }
}
pub fn edges_mut(t: &mut Term) -> impl Iterator<Item = &mut Edge> {
    let (a, b) = match t {
        Term::Jump(e) => (Some(e), None),
        Term::Branch { then, els, .. } => (Some(then), Some(els)),
        _ => (None, None),
    };
    a.into_iter().chain(b)
}

/// Replace every operand of a node. Argument ranges are never shared between calls.
#[inline]
pub fn map_operands(op: &mut Op, pool: &mut [Value], mut f: impl FnMut(Value) -> Value) {
    match op {
        Op::Param | Op::Const(_) | Op::PrintStr(_) | Op::SlotAddr(_) | Op::StrAddr(_) | Op::TableAddr(_) | Op::FnAddr(_) => {}
        Op::Bin { a, b, .. } | Op::Cmp { a, b, .. } | Op::MulHi { a, b }
        | Op::Rotate { a, b, .. } | Op::DivUnchecked { a, b } | Op::RemUnchecked { a, b } | Op::Join { a, b } => { *a = f(*a); *b = f(*b) }
        Op::Not(a) | Op::Neg { a, .. } | Op::Cast(a) | Op::Bits(a) | Op::PrintVal(a) | Op::PrintFixed { a, .. }
        | Op::Float { a, .. } | Op::Bit { a, .. } | Op::Half { a, .. } | Op::Load { addr: a, .. } => *a = f(*a),
        Op::Store { addr, a, .. } => { *addr = f(*addr); *a = f(*a) }
        Op::Vector { a, b, c, .. } => { *a = f(*a); *b = f(*b); *c = f(*c) }
        Op::Packet { a, b, .. } => { *a = f(*a); if let Some(x) = b { *x = f(*x) } }
        Op::Copy { to, from, .. } => { *to = f(*to); *from = f(*from) }
        Op::Bounds { index, len, .. } => { *index = f(*index); *len = f(*len) }
        Op::Format { a, buf, .. } | Op::FormatFixed { a, buf, .. } => { *a = f(*a); *buf = f(*buf) }
        Op::PrintBytes { addr, len } | Op::PanicBytes { addr, len, .. } => { *addr = f(*addr); *len = f(*len) }
        Op::Select { cond, a, b } => { *cond = f(*cond); *a = f(*a); *b = f(*b) }
        Op::Fma { a, b, c } => { *a = f(*a); *b = f(*b); *c = f(*c) }
        Op::Call { args, .. } | Op::CallAt { args } | Op::Atomic { args, .. } | Op::CallC { args, .. } => pool[args.start as usize..(args.start + args.len) as usize].iter_mut().for_each(|v| *v = f(*v)),
    }
}
/// Give a call that was copied its own arguments.
pub fn own_args(op: &mut Op, pool: &mut Vec<Value>) {
    if let Op::Call { args, .. } | Op::CallAt { args } | Op::Atomic { args, .. } | Op::CallC { args, .. } = op {
        let old = args.start as usize..(args.start + args.len) as usize;
        args.start = pool.len() as u32;
        pool.extend_from_within(old);
    }
}
/// Every value a terminator uses, edge arguments included.
#[inline]
pub fn map_term(t: &mut Term, mut f: impl FnMut(Value) -> Value) {
    match t {
        Term::Branch { cond, .. } => *cond = f(*cond),
        Term::Return(Some(v)) => *v = f(*v),
        _ => {}
    }
    for e in edges_mut(t) { for a in &mut e.args { *a = f(*a) } }
}

/// Call `f` on every value a terminator uses, edge arguments included.
pub fn for_term(t: &Term, mut f: impl FnMut(Value)) {
    if let Term::Branch { cond: v, .. } | Term::Return(Some(v)) = t { f(*v) }
    for e in t.edges() { e.args.iter().for_each(|v| f(*v)) }
}

/// Follow replacements to their end.
#[inline]
pub fn resolve(rep: &[Value], mut v: Value) -> Value {
    while rep[v.0 as usize] != v { v = rep[v.0 as usize] }
    v
}
/// Several passes in succession need a replacement per node, including
/// nodes they append. Keep the spare capacity between them.
pub fn identity(n: usize) -> Vec<Value> {
    let mut rep = CFG_POOL.with(|p| std::mem::take(&mut p.borrow_mut().replacements));
    rep.clear();
    rep.extend((0..n as u32).map(Value));
    rep
}

pub fn recycle(rep: Vec<Value>) {
    if rep.capacity() <= POOL_CAP { CFG_POOL.with(|p| p.borrow_mut().replacements = rep); }
}

/// Apply replacements everywhere.
pub fn rewrite(f: &mut Func, rep: &[Value]) {
    let Func { blocks, nodes, pool, .. } = f;
    for b in blocks {
        for &v in &b.nodes { map_operands(&mut nodes[v.0 as usize].op, pool, |v| resolve(rep, v)) }
        map_term(&mut b.term, |v| resolve(rep, v));
    }
}

/// Block parameters being made for variables, each with one argument for every
/// edge into its block.
#[derive(Default)]
pub struct Joins { list: Vec<Join>, args: Vec<(u32, Value)> }
struct Join { v: Value, block: u32, start: u32, len: u32 }
impl Joins {
    pub fn take() -> Self { CFG_POOL.with(|p| std::mem::take(&mut p.borrow_mut().joins)) }
    pub fn recycle(mut self) {
        if self.args.capacity() <= POOL_CAP && self.list.capacity() <= POOL_CAP {
            self.args.clear();
            self.list.clear();
            CFG_POOL.with(|p| p.borrow_mut().joins = self);
        }
    }
    pub fn is_empty(&self) -> bool { self.list.is_empty() }
    pub fn add(&mut self, v: Value, block: u32, args: &[(u32, Value)]) {
        self.list.push(Join { v, block, start: self.args.len() as u32, len: args.len() as u32 });
        self.args.extend_from_slice(args);
    }
    fn args(&self, j: &Join) -> &[(u32, Value)] { &self.args[j.start as usize..(j.start + j.len) as usize] }
    /// Find parameters that are copies of one other value. Returns whether there were any.
    pub fn copies(&self, rep: &mut [Value]) -> bool {
        let no = Value(NONE);
        let mut any = false;
        for _ in 0..16 {
            let mut again = false;
            for j in &self.list {
                if rep[j.v.0 as usize] != j.v { continue }
                let mut same = no;
                let copy = self.args(j).iter().all(|a| {
                    let a = resolve(rep, a.1);
                    if a == j.v || a == same { return true }
                    std::mem::replace(&mut same, a) == no
                });
                if copy && same != no { rep[j.v.0 as usize] = same; again = true }
            }
            any |= again;
            if !again { break }
        }
        any
    }
    /// Enter those that are left into their blocks and the edges to them.
    pub fn connect(&self, rep: &[Value], blocks: &mut [Block]) {
        for j in &self.list {
            if rep[j.v.0 as usize] != j.v { continue }
            blocks[j.block as usize].params.push(j.v);
            for &(e, a) in self.args(j) {
                let e = edges_mut(&mut blocks[e as usize / 2].term).nth(e as usize % 2);
                if let Some(e) = e { e.args.push(a) }
            }
        }
    }
}

/// A hash for keys made of two small numbers.
#[derive(Default)]
pub struct Mix(u64);
impl std::hash::Hasher for Mix {
    fn write(&mut self, _: &[u8]) { unreachable!("only u64 keys") }
    fn write_u64(&mut self, k: u64) { let k = k.wrapping_mul(0x9E37_79B9_7F4A_7C15); self.0 = k ^ k >> 32 }
    fn finish(&self) -> u64 { self.0 }
}
pub type Map<T> = std::collections::HashMap<u64, T, std::hash::BuildHasherDefault<Mix>>;

/// The value of each variable at the end of each block, as far as it is known.
pub struct Defs { width: usize, kind: Kind }
enum Kind { Table(Vec<Value>), Map(Map<Value>) }
/// Above this many entries, the table is a hash map.
const MAX_TABLE: usize = 1 << 21;
impl Defs {
    pub fn new(blocks: usize, width: usize) -> Defs {
        Defs { width, kind: if blocks * width <= MAX_TABLE { Kind::Table(vec![Value(NONE); blocks * width]) } else { Kind::Map(Map::default()) } }
    }
    pub fn with_buf(blocks: usize, width: usize, mut buf: Vec<Value>) -> Defs {
        if blocks * width <= MAX_TABLE {
            buf.clear();
            buf.resize(blocks * width, Value(NONE));
            Defs { width, kind: Kind::Table(buf) }
        } else {
            Defs { width, kind: Kind::Map(Map::default()) }
        }
    }
    pub fn into_buf(self) -> Vec<Value> {
        match self.kind { Kind::Table(v) => v, Kind::Map(_) => vec![] }
    }
    /// `Value(NONE)` if unknown.
    pub fn get(&self, b: u32, l: u32) -> Value {
        match &self.kind {
            Kind::Table(t) => t[b as usize * self.width + l as usize],
            Kind::Map(m) => m.get(&((b as u64) << 32 | l as u64)).copied().unwrap_or(Value(NONE)),
        }
    }
    pub fn set(&mut self, b: u32, l: u32, v: Value) {
        match &mut self.kind {
            Kind::Table(t) => t[b as usize * self.width + l as usize] = v,
            Kind::Map(m) => { m.insert((b as u64) << 32 | l as u64, v); }
        }
    }
}

/// Incoming edges of each block, ordered by source.
pub struct Preds { start: Vec<u32>, list: Vec<u32> }
impl Drop for Preds {
    fn drop(&mut self) {
        if self.start.capacity() > 0 && self.start.capacity() <= POOL_CAP && self.list.capacity() <= POOL_CAP {
            let start = std::mem::take(&mut self.start);
            let list = std::mem::take(&mut self.list);
            let _ = CFG_POOL.try_with(|p| {
                let mut p = p.borrow_mut();
                if p.preds.len() < 2 { p.preds.push((start, list)); }
            });
        }
    }
}
impl Preds {
    pub fn new(f: &Func) -> Preds {
        Preds::from_edges(f.blocks.len(), || f.blocks.iter().enumerate().flat_map(|(b, bl)| bl.term.edges().enumerate().map(move |(side, e)| (b * 2 + side, e.to.0 as usize))))
    }
    /// From (edge, target) pairs.
    pub fn from_edges<I: Iterator<Item = (usize, usize)>>(n: usize, edges: impl Fn() -> I) -> Preds {
        let (mut start, mut list) = CFG_POOL.with(|p| p.borrow_mut().preds.pop()).unwrap_or_default();
        start.clear();
        start.resize(n + 2, 0);
        for (_, to) in edges() { start[to + 2] += 1 }
        for i in 2..n + 2 { start[i] += start[i - 1] }
        list.clear();
        list.resize(start[n + 1] as usize, 0);
        for (e, to) in edges() {
            list[start[to + 1] as usize] = e as u32;
            start[to + 1] += 1;
        }
        Preds { start, list }
    }
    pub fn of(&self, b: usize) -> &[u32] { &self.list[self.start[b] as usize..self.start[b + 1] as usize] }
}

/// Dominators. Blocks must be in reverse postorder.
pub struct Dom {
    pub idom: Vec<u32>,
    pub first_child: Vec<u32>,
    /// Children of one block are in block order.
    pub next_child: Vec<u32>,
    enter: Vec<u32>,
    leave: Vec<u32>,
}
impl Drop for Dom {
    fn drop(&mut self) {
        if self.idom.capacity() > 0 && self.idom.capacity() <= POOL_CAP {
            let v = (
                std::mem::take(&mut self.idom),
                std::mem::take(&mut self.first_child),
                std::mem::take(&mut self.next_child),
                std::mem::take(&mut self.enter),
                std::mem::take(&mut self.leave),
            );
            let _ = CFG_POOL.try_with(|p| {
                let mut p = p.borrow_mut();
                if p.dom.len() < 2 { p.dom.push(v); }
            });
        }
    }
}
impl Dom {
    pub fn new(n: usize, preds: &Preds) -> Dom {
        let (mut idom, mut first_child, mut next_child, mut enter, mut leave) =
            CFG_POOL.with(|p| p.borrow_mut().dom.pop()).unwrap_or_default();
        idom.clear();
        idom.resize(n, NONE);
        idom[0] = 0;
        let mut again = true;
        let mut first_pass = true;
        while again {
            again = false;
            let mut skipped = false;
            for b in 1..n {
                let mut new = NONE;
                // Last to first: each search then starts near the end of the one
                // before, also when thousands of blocks jump to one place.
                for &e in preds.of(b).iter().rev() {
                    let p = e / 2;
                    if idom[p as usize] == NONE { skipped = true; continue }
                    if new == NONE { new = p; continue }
                    let (mut x, mut y) = (p, new);
                    while x != y {
                        while x > y { x = idom[x as usize] }
                        while y > x { y = idom[y as usize] }
                    }
                    new = x;
                }
                if idom[b] != new { idom[b] = new; again = true }
            }
            if first_pass && !skipped { break }
            first_pass = false;
        }
        first_child.clear();
        first_child.resize(n, NONE);
        next_child.clear();
        next_child.resize(n, NONE);
        for b in (1..n).rev() {
            let d = idom[b] as usize;
            next_child[b] = first_child[d];
            first_child[d] = b as u32;
        }
        // Number the tree so that `dominates` is two comparisons.
        enter.clear();
        enter.resize(n, 0);
        leave.clear();
        leave.resize(n, 0);
        let (mut b, mut t) = (0usize, 0u32);
        'walk: loop {
            enter[b] = t;
            t += 1;
            if first_child[b] != NONE { b = first_child[b] as usize; continue }
            loop {
                leave[b] = t;
                if b == 0 { break 'walk }
                if next_child[b] != NONE { b = next_child[b] as usize; continue 'walk }
                b = idom[b] as usize;
            }
        }
        Dom { idom, first_child, next_child, enter, leave }
    }
    pub fn dominates(&self, a: usize, b: usize) -> bool { self.enter[a] <= self.enter[b] && self.enter[b] < self.leave[a] }
}

/// Natural loops. Inner loops have smaller numbers than the loops around them.
pub struct Loops { pub header: Vec<u32>, pub parent: Vec<u32>, pub depth: Vec<u32>, pub of: Vec<u32> }
impl Drop for Loops {
    fn drop(&mut self) {
        if self.of.capacity() > 0 && self.of.capacity() <= POOL_CAP {
            let v = (
                std::mem::take(&mut self.header),
                std::mem::take(&mut self.parent),
                std::mem::take(&mut self.depth),
                std::mem::take(&mut self.of),
            );
            let _ = CFG_POOL.try_with(|p| {
                let mut p = p.borrow_mut();
                if p.loops.len() < 2 { p.loops.push(v); }
            });
        }
    }
}
impl Loops {
    pub fn new(n: usize, preds: &Preds, dom: &Dom) -> Loops {
        let (mut header, mut parent, mut depth, mut of) =
            CFG_POOL.with(|p| p.borrow_mut().loops.pop()).unwrap_or_default();
        header.clear();
        parent.clear();
        depth.clear();
        of.clear();
        of.resize(n, NONE);
        let mut l = Loops { header, parent, depth, of };
        let mut work = CFG_POOL.with(|p| std::mem::take(&mut p.borrow_mut().work));
        work.clear();
        for h in (1..n).rev() {
            work.extend(preds.of(h).iter().map(|e| e / 2).filter(|&p| p as usize >= h && dom.dominates(h, p as usize)));
            if work.is_empty() { continue }
            let id = l.header.len() as u32;
            l.header.push(h as u32);
            l.parent.push(NONE);
            l.of[h] = id;
            while let Some(b) = work.pop() {
                let mut inner = l.of[b as usize];
                if inner == NONE {
                    l.of[b as usize] = id;
                    work.extend(preds.of(b as usize).iter().map(|e| e / 2));
                    continue;
                }
                while inner != id && l.parent[inner as usize] != NONE { inner = l.parent[inner as usize] }
                if inner == id { continue }
                l.parent[inner as usize] = id;
                work.extend(preds.of(l.header[inner as usize] as usize).iter().map(|e| e / 2));
            }
        }
        if work.capacity() <= POOL_CAP { CFG_POOL.with(|p| p.borrow_mut().work = work); }
        l.depth.resize(l.header.len(), 1);
        for i in (0..l.header.len()).rev() {
            if l.parent[i] != NONE { l.depth[i] = l.depth[l.parent[i] as usize] + 1 }
        }
        l
    }
    /// Is loop `inner` (or NONE) the loop `outer` or inside it?
    pub fn within(&self, mut inner: u32, outer: u32) -> bool {
        // Parents have larger numbers.
        while inner < outer { inner = self.parent[inner as usize] }
        inner == outer
    }
}

/// Keep only the blocks in `order`, in that order.
fn permute(f: &mut Func, order: &[u32]) {
    if order.len() == f.blocks.len() && order.iter().enumerate().all(|(i, &b)| i as u32 == b) { return }
    let mut place = CFG_POOL.with(|p| std::mem::take(&mut p.borrow_mut().place));
    place.clear();
    place.resize(f.blocks.len(), NONE);
    for (i, &b) in order.iter().enumerate() { place[b as usize] = i as u32 }
    let remap = |b: &mut Block| {
        for e in edges_mut(&mut b.term) { e.to = BlockId(place[e.to.0 as usize]) }
    };
    // When blocks were only deleted, compact in place.
    if order.is_sorted() {
        let mut at = 0;
        f.blocks.retain_mut(|b| {
            let keep = place[at] != NONE;
            at += 1;
            if keep { remap(b) }
            keep
        });
    } else {
        let mut old = std::mem::take(&mut f.blocks);
        f.blocks = order.iter().map(|&b| {
            let empty = Block { params: vec![], nodes: vec![], term: Term::Unreachable, loop_depth: 0 };
            let mut b = std::mem::replace(&mut old[b as usize], empty);
            remap(&mut b);
            b
        }).collect();
    }
    if place.capacity() <= POOL_CAP { CFG_POOL.with(|p| p.borrow_mut().place = place); }
}

/// Drop unreachable blocks and restore reverse postorder.
pub fn reorder(f: &mut Func) {
    if f.blocks.len() <= 1 { return }
    let (mut seen, mut out, mut stack) = CFG_POOL.with(|p| {
        let mut p = p.borrow_mut();
        (std::mem::take(&mut p.rpo_seen), std::mem::take(&mut p.rpo_out), std::mem::take(&mut p.rpo_stack))
    });
    seen.clear();
    seen.resize(f.blocks.len(), false);
    out.clear();
    stack.clear();
    // Successors are visited last to first, so that the first ends up next to its source.
    stack.push((0u32, 2u32));
    seen[0] = true;
    while let Some((b, left)) = stack.last_mut() {
        if *left == 0 { out.push(*b); stack.pop(); continue }
        *left -= 1;
        let to = match (&f.blocks[*b as usize].term, *left) {
            (Term::Jump(e), 0) | (Term::Branch { then: e, .. }, 0) | (Term::Branch { els: e, .. }, 1) => e.to.0,
            _ => continue,
        };
        if !std::mem::replace(&mut seen[to as usize], true) { stack.push((to, 2)) }
    }
    out.reverse();
    permute(f, &out);
    CFG_POOL.with(|p| {
        let mut p = p.borrow_mut();
        if seen.capacity() <= POOL_CAP { p.rpo_seen = seen; }
        if out.capacity() <= POOL_CAP { p.rpo_out = out; }
        if stack.capacity() <= POOL_CAP { p.rpo_stack = stack; }
    });
}

/// The final order: loops in one piece, blocks that only lead to a panic last.
/// Also sets `loop_depth`, renumbers nodes in the order they appear, and drops
/// strings and slots that are no longer used.
pub fn finish(f: &mut Func, layout: Option<(Preds, Loops)>) {
    let n = f.blocks.len();
    if n > 1 {
        debug_assert!(layout.as_ref().is_none_or(|(p, _)| {
            let now = Preds::new(f);
            p.start == now.start && p.list == now.list
        }));
        let (preds, loops) = layout.unwrap_or_else(|| {
            let preds = Preds::new(f);
            let loops = Loops::new(n, &preds, &Dom::new(n, &preds));
            (preds, loops)
        });
        for b in 0..n { f.blocks[b].loop_depth = if loops.of[b] == NONE { 0 } else { loops.depth[loops.of[b] as usize] } }
        let (mut cold, mut wait, mut top, mut below, mut order) = CFG_POOL.with(|p| {
            let mut p = p.borrow_mut();
            (
                std::mem::take(&mut p.fin_cold),
                std::mem::take(&mut p.fin_wait),
                std::mem::take(&mut p.fin_top),
                std::mem::take(&mut p.fin_below),
                std::mem::take(&mut p.fin_order),
            )
        });
        cold.clear();
        cold.resize(n, false);
        for b in (1..n).rev() {
            let t = &f.blocks[b].term;
            cold[b] = matches!(t, Term::Panic { .. } | Term::Unreachable)
                || t.edges().next().is_some() && t.edges().all(|e| e.to.0 as usize > b && cold[e.to.0 as usize]);
        }
        // Topological order of the forward edges, staying in the innermost loop
        // while it has blocks ready.
        wait.clear();
        wait.extend((0..n).map(|b| preds.of(b).iter().filter(|&&e| e as usize / 2 < b).count() as u32));
        let count = loops.header.len();
        top.clear();
        top.resize(count + 1, NONE);
        below.clear();
        below.resize(n, NONE);
        let slot = |l: u32| if l == NONE { count } else { l as usize };
        order.clear();
        order.push(0u32);
        let (mut at, mut here) = (0usize, NONE);
        'all: loop {
            let sides: [Option<u32>; 2] = match &f.blocks[at].term {
                Term::Jump(e) => [None, Some(e.to.0)],
                Term::Branch { then, els, .. } => [Some(els.to.0), Some(then.to.0)],
                _ => [None, None],
            };
            for s in sides.into_iter().flatten().filter(|&s| s as usize > at) {
                wait[s as usize] -= 1;
                if wait[s as usize] > 0 || cold[s as usize] { continue }
                let l = loops.of[s as usize];
                let l = if l != NONE && loops.header[l as usize] == s { loops.parent[l as usize] } else { l };
                below[s as usize] = top[slot(l)];
                top[slot(l)] = s;
            }
            while top[slot(here)] == NONE {
                if here == NONE { break 'all }
                here = loops.parent[here as usize];
            }
            at = top[slot(here)] as usize;
            top[slot(here)] = below[at];
            here = loops.of[at];
            order.push(at as u32);
        }
        order.extend((1..n as u32).filter(|&b| cold[b as usize]));
        debug_assert_eq!(order.len(), n);
        permute(f, &order);
        CFG_POOL.with(|p| {
            let mut p = p.borrow_mut();
            if cold.capacity() <= POOL_CAP { p.fin_cold = cold; }
            if wait.capacity() <= POOL_CAP { p.fin_wait = wait; }
            if top.capacity() <= POOL_CAP { p.fin_top = top; }
            if below.capacity() <= POOL_CAP { p.fin_below = below; }
            if order.capacity() <= POOL_CAP { p.fin_order = order; }
        });
    }
    let mut new = CFG_POOL.with(|p| std::mem::take(&mut p.borrow_mut().fin_new));
    new.clear();
    new.resize(f.nodes.len(), Value(NONE));
    let mut nodes = Vec::with_capacity(f.nodes.len());
    for b in &mut f.blocks {
        for v in b.params.iter_mut().chain(&mut b.nodes) {
            let to = Value(nodes.len() as u32);
            nodes.push(f.nodes[v.0 as usize]);
            new[v.0 as usize] = to;
            *v = to;
        }
    }
    let mut pool = if f.pool.is_empty() { vec![] } else { Vec::with_capacity(f.pool.len()) };
    for n in &mut nodes {
        if !f.pool.is_empty() && let Op::Call { args, .. } | Op::CallAt { args } | Op::Atomic { args, .. } | Op::CallC { args, .. } = &mut n.op {
            let start = pool.len() as u32;
            pool.extend_from_slice(&f.pool[args.start as usize..(args.start + args.len) as usize]);
            args.start = start;
        }
        map_operands(&mut n.op, &mut pool, |v| new[v.0 as usize]);
    }
    for b in &mut f.blocks { map_term(&mut b.term, |v| new[v.0 as usize]) }
    if new.capacity() <= POOL_CAP { CFG_POOL.with(|p| p.borrow_mut().fin_new = new); }
    (f.nodes, f.pool) = (nodes, pool);
    if !f.strs.is_empty() {
        let mut old = std::mem::take(&mut f.strs);
        let mut place = vec![NONE; old.len()];
        let mut keep = |n: &mut u32| {
            let at = &mut place[*n as usize];
            if *at == NONE { *at = f.strs.len() as u32; f.strs.push(std::mem::take(&mut old[*n as usize])) }
            *n = *at;
        };
        for b in &mut f.blocks {
            for &v in &b.nodes { if let Op::PrintStr(n) | Op::StrAddr(n) = &mut f.nodes[v.0 as usize].op { keep(n) } }
            if let Term::Panic { msg, .. } = &mut b.term { keep(msg) }
        }
    }
    if !f.tables.is_empty() {
        let old = std::mem::take(&mut f.tables);
        let mut place = vec![NONE; old.len()];
        for b in &f.blocks {
            for &v in &b.nodes {
                let Op::TableAddr(n) = &mut f.nodes[v.0 as usize].op else { continue };
                let at = &mut place[*n as usize];
                if *at == NONE { *at = f.tables.len() as u32; f.tables.push(old[*n as usize].clone()) }
                *n = *at;
            }
        }
    }
    if !f.slots.is_empty() {
        let old = std::mem::take(&mut f.slots);
        let mut place = vec![NONE; old.len()];
        for n in &mut f.nodes {
            let Op::SlotAddr(s) = &mut n.op else { continue };
            let at = &mut place[s.0 as usize];
            if *at == NONE { *at = f.slots.len() as u32; f.slots.push(old[s.0 as usize]) }
            s.0 = *at;
        }
    }
}
