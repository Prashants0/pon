//! Numbers that a loop works on side by side, such as the sums `x`, `y` and `z` of all forces, become the lanes of one
//! vector for as long as the loop runs. That takes fewer operations, and fewer registers: with ten sums there are none
//! left on x86-64 for what the loop computes.
//!
//! A *track* is one such number: a parameter of the loop's header, and everything it becomes in one turn, by operations
//! with one other operand each and as parameters where ways meet. Tracks with the same shape go together. Nothing else in the
//! loop may look at them. Before the loop the lanes are put side by side, and behind it they are taken apart.
//! The other operands are put side by side too, or loaded at once if they stand so in memory and the loop does not
//! write there. `pairs`, which comes after this, makes vectors of the operations that they are from, where that is good.
//!
//! Each number is computed by the operations of the program in their order, so all results are the same to the bit,
//! except for the bits of a NaN, which Rust leaves open.
//!
//! Only loops without calls and without other loops inside are looked at: no vector register survives a call.
use crate::cfg::*;
use crate::mem::{self, Checked, Index, Lent, Place, Slots, Write};
use tovi_ir::{BinOp, Ty};
use tovi_ssa::{Block, BlockId, Edge, Func, Loc, Node, Op, Term, Value};

/// Loops, nodes in a loop, tracks of a loop and steps of a track that are looked at.
const LOOPS: usize = 64;
const SIZE: usize = 1500;
const TRACKS: usize = 24;
const STEPS: usize = 32;
/// How far the operands of what is added are looked at.
const DEPTH: u32 = 3;

/// What a track is at one place.
#[derive(Clone, Copy)]
enum Step {
    /// A parameter of this block.
    Param { block: u32, at: u32 },
    /// An operation on the step `of` and another value. `first`: the step is its first operand.
    Do { block: u32, of: u32, with: Value, first: bool, op: BinOp, loc: Loc },
}
struct Track { ty: Ty, steps: Vec<(Value, Step)>, /** Equal for tracks of the same shape */ shape: Vec<u32> }

/// Where a value is used in the loop: by a node, or as an argument of an edge (block * 2 + side).
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum User { Node(u32, Value), Edge(u32, u32) }

struct Loop<'a> {
    f: &'a Func,
    x64: bool,
    blocks: Vec<u32>,
    inside: Vec<bool>,
    header: u32,
    /// The users in the loop of each value, by number of the value.
    users: Vec<(Value, User)>,
    /// How often each value is used in the whole function.
    uses: &'a [u32],
    block_of: &'a [u32],
    /// Where in its block each node stands.
    place: &'a [u32],
    /// Loads that find the same at any place in a turn behind them.
    steady: Vec<(Value, Place)>,
}

/// Tracks that become one vector.
struct Pack { lanes: Vec<usize>, made: Vec<Value> }

/// `ordered`: the blocks are in reverse postorder already.
pub fn sums(f: &mut Func, lent: &[Lent], x64: bool, ordered: bool) -> bool {
    let numbers = |f: &Func, b: &Block| b.params.iter().filter(|&&p| matches!(f.ty(p), Ty::F32 | Ty::F64)).nth(1).is_some();
    if f.blocks.len() < 2 || !f.blocks[1..].iter().any(|b| numbers(f, b)) { return false }
    if !ordered { reorder(f) }
    let n = f.blocks.len();
    let preds = Preds::new(f);
    let mut dom = Dom::new(n, &preds);
    let loops = Loops::new(n, &preds, &dom);
    let mut picked: Vec<usize> = (0..loops.header.len()).filter(|&l| !loops.parent.contains(&(l as u32)) && numbers(f, &f.blocks[loops.header[l] as usize])).collect();
    picked.truncate(LOOPS);
    // In the order of the program: what comes out of one loop may go into the next one.
    picked.sort_by_key(|&l| loops.header[l]);
    if picked.is_empty() { return false }
    let mut uses = vec![0u32; f.nodes.len()];
    let mut block_of = vec![NONE; f.nodes.len()];
    let mut place = vec![0; f.nodes.len()];
    for (b, bl) in f.blocks.iter().enumerate() {
        for &v in &bl.params { block_of[v.0 as usize] = b as u32 }
        for (i, &v) in bl.nodes.iter().enumerate() { place[v.0 as usize] = i as u32; block_of[v.0 as usize] = b as u32; f.node(v).op.operands(&f.pool, |u| uses[u.0 as usize] += 1) }
        for_term(&bl.term, |u| uses[u.0 as usize] += 1);
    }
    let slots = Slots::all(f, lent);
    let mut plans = vec![];
    for l in picked {
        let blocks: Vec<u32> = (0..n as u32).filter(|&b| loops.of[b as usize] == l as u32).collect();
        let nodes = || blocks.iter().flat_map(|&b| &f.blocks[b as usize].nodes);
        if nodes().count() > SIZE || nodes().any(|&v| mem::is_call(&f.node(v).op, f.ty(v))) { continue }
        let mut inside = vec![false; n];
        for &b in &blocks { inside[b as usize] = true }
        let mut x = Loop { f, x64, header: loops.header[l], blocks, inside, users: vec![], uses: &uses, block_of: &block_of, place: &place, steady: vec![] };
        x.prepare(&slots, lent);
        let tracks = x.tracks();
        let packs = x.packs(&tracks);
        if !packs.is_empty() { plans.push((x.blocks, x.inside, tracks, packs, x.steady)) }
    }
    if plans.is_empty() { return false }
    for (blocks, inside, tracks, packs, steady) in plans { write(f, &mut dom, &blocks, &inside, &tracks, packs, &steady) }
    crate::clean::dead(f);
    reorder(f);
    true
}

impl Loop<'_> {
    fn prepare(&mut self, slots: &Slots, lent: &[Lent]) {
        let f = self.f;
        let mut writes: Vec<Write> = vec![];
        for &b in &self.blocks {
            let bl = &f.blocks[b as usize];
            let mut checked = Checked::default();
            for &v in &bl.nodes {
                let n = f.node(v);
                n.op.operands(&f.pool, |u| self.users.push((u, User::Node(b, v))));
                match n.op {
                    Op::Load { addr, off } if matches!(n.ty, Ty::F32 | Ty::F64) => self.steady.push((v, mem::place(f, slots, addr, off as i64, n.ty.size() as u64, |v| checked.range(f, v)).of_type(n.ty))),
                    Op::Load { .. } => {}
                    _ => {
                        mem::touches(f, slots, lent, &n.op, n.ty, |v| checked.range(f, v), |w, _, changes| if changes { writes.push(w) });
                        checked.pass(f, &n.op);
                    }
                }
            }
            if let Term::Branch { cond, .. } = bl.term { self.users.push((cond, User::Node(b, Value(NONE)))) }
            for (side, e) in bl.term.edges().enumerate() {
                for (i, &a) in e.args.iter().enumerate() { self.users.push((a, User::Edge(b * 2 + side as u32, i as u32))) }
            }
        }
        self.users.sort_unstable();
        self.steady.retain(|(_, p)| p.index != Index::Other && !writes.iter().any(|w| w.hits(p, slots)));
    }
    fn users(&self, v: Value) -> &[(Value, User)] {
        let at = self.users.partition_point(|u| u.0 < v);
        &self.users[at..][..self.users[at..].partition_point(|u| u.0 == v)]
    }

    fn tracks(&self) -> Vec<Track> {
        let params = &self.f.blocks[self.header as usize].params;
        let mut all: Vec<Track> = vec![];
        for (i, &p) in params.iter().enumerate() {
            if all.len() < TRACKS && matches!(self.f.ty(p), Ty::F32 | Ty::F64) && let Some(t) = self.track(p, i as u32) { all.push(t) }
        }
        // Where two of them meet, they are none.
        let own = |t: &Track, v: Value| t.steps.iter().any(|s| s.0 == v);
        let good: Vec<bool> = all.iter().enumerate().map(|(i, t)| !all.iter().enumerate().any(|(j, o)| i != j && o.steps.iter().any(|s| own(t, s.0)))).collect();
        let mut good = good.into_iter();
        all.retain(|_| good.next().unwrap());
        all
    }
    fn track(&self, p: Value, at: u32) -> Option<Track> {
        let f = self.f;
        let mut steps = vec![(p, Step::Param { block: self.header, at })];
        let mut shape = vec![f.ty(p) as u32];
        let mut next = 0;
        let mut does = false;
        while next < steps.len() {
            let (v, of) = (steps[next].0, next as u32);
            next += 1;
            for &(_, user) in self.users(v) {
                match user {
                    User::Node(block, by) => {
                        let Op::Bin { op: op @ (BinOp::Add | BinOp::Sub | BinOp::Mul | BinOp::Div), a, b, loc, .. } = f.nodes.get(by.0 as usize)?.op else { return None };
                        if a == b { return None }
                        // Which operand of a sum or product comes first is only seen in the bits of a NaN.
                        let first = a == v || matches!(op, BinOp::Add | BinOp::Mul);
                        does = true;
                        shape.extend([1, of, block, op as u32, first as u32]);
                        steps.push((by, Step::Do { block, of, with: if a == v { b } else { a }, first, op, loc }));
                    }
                    User::Edge(e, i) => {
                        let to = edge(f, e).to.0;
                        if !self.inside[to as usize] { continue }
                        let q = f.blocks[to as usize].params[i as usize];
                        // Not the one of another number
                        if to == self.header && q != p { return None }
                        if !steps.iter().any(|s| s.0 == q) { shape.extend([2, to]); steps.push((q, Step::Param { block: to, at: i })) }
                    }
                }
                if steps.len() > STEPS { return None }
            }
        }
        let own = |v: Value| steps.iter().position(|s| s.0 == v);
        if !does || steps.iter().any(|s| matches!(s.1, Step::Do { with, .. } if own(with).is_some())) { return None }
        // What comes in on each edge
        for &b in &self.blocks {
            for (side, e) in f.blocks[b as usize].term.edges().enumerate() {
                for (k, s) in steps.iter().enumerate() {
                    if let Step::Param { block, at } = s.1 && block == e.to.0 { shape.extend([3, b * 2 + side as u32, k as u32, own(e.args[at as usize]).map_or(NONE, |k| k as u32)]) }
                }
            }
        }
        Some(Track { ty: f.ty(p), steps, shape })
    }

    /// Are these loads of numbers one behind the other, which may as well be done later?
    fn row(&self, l: &[Value]) -> bool { row(&self.steady, l) }

    /// What it saves if these values, which `block` needs, are one vector. An operation is 2.
    fn gain(&self, l: &[Value], block: u32, depth: u32) -> i32 {
        let less = l.len() as i32 - 1;
        let f = self.f;
        if l.iter().all(|&v| matches!(f.node(v).op, Op::Const(_))) { return 0 }
        // ARM64 multiplies all lanes by one number, and loads two at once anyway.
        if l[1..].iter().all(|&v| v == l[0]) { return if self.x64 { -2 } else { -1 } }
        if self.row(l) { return if l.iter().any(|&v| self.uses[v.0 as usize] > 1) { -1 } else if self.x64 { 2 * less } else { less } }
        let halves = if l.len() == 4 { self.gain(&l[..2], block, depth) + self.gain(&l[2..], block, depth) - 2 } else { -2 };
        let alike = |a: Value, b: Value| match (f.node(a).op, f.node(b).op) { (Op::Bin { op: p, .. }, Op::Bin { op: q, .. }) => p == q, _ => false };
        if depth == 0 || !l.iter().all(|&v| self.block_of[v.0 as usize] == block && self.uses[v.0 as usize] == 1 && alike(l[0], v)) { return halves }
        let sides = |second: bool| -> Vec<Value> { l.iter().map(|&v| match f.node(v).op { Op::Bin { a, b, .. } => if second { b } else { a }, _ => unreachable!() }).collect() };
        halves.max(2 * less + self.gain(&sides(false), block, depth - 1) + self.gain(&sides(true), block, depth - 1))
    }
    /// What it saves in a turn that does all of them if these tracks are one vector.
    fn saves(&self, tracks: &[Track], lanes: &[usize]) -> i32 {
        let less = lanes.len() as i32 - 1;
        let first = &tracks[lanes[0]];
        (0..first.steps.len()).map(|k| match first.steps[k].1 {
            Step::Do { block, .. } => {
                let with: Vec<Value> = lanes.iter().map(|&t| match tracks[t].steps[k].1 { Step::Do { with, .. } => with, _ => unreachable!() }).collect();
                2 * less + self.gain(&with, block, DEPTH)
            }
            Step::Param { .. } => 0,
        }).sum()
    }
    /// Are there more numbers in the loop than registers?
    fn crowded(&self) -> bool {
        let f = self.f;
        let float = |v: Value| f.ty(v).is_float() && !matches!(f.node(v).op, Op::Const(_));
        // For all of the loop: what comes from outside, and what goes from turn to turn
        let mut all = f.blocks[self.header as usize].params.iter().filter(|&&v| float(v)).count() as i32;
        // From where to where each other one is needed. The blocks are taken one after the other.
        let mut ends: Vec<((u32, u32), i32)> = vec![];
        let mut at = 0;
        while at < self.users.len() {
            let v = self.users[at].0;
            let users = self.users(v);
            at += users.len();
            if !float(v) { continue }
            let from = self.block_of[v.0 as usize];
            if !self.inside[from as usize] { all += 1; continue }
            // A number that goes to a parameter takes the register of the one before.
            if f.node(v).op == Op::Param || users.iter().any(|u| matches!(u.1, User::Edge(..))) { continue }
            let last = users.iter().map(|u| match u.1 { User::Node(b, by) => (b, self.place.get(by.0 as usize).copied().unwrap_or(NONE)), User::Edge(..) => unreachable!() }).max().unwrap();
            ends.extend([((from, self.place[v.0 as usize]), 1), (last, -1)]);
        }
        ends.sort_unstable();
        let (mut now, mut most) = (0, 0);
        for e in ends { now += e.1; most = most.max(now) }
        all + most > if self.x64 { 14 } else { 30 }
    }
    fn packs(&self, tracks: &[Track]) -> Vec<Pack> {
        // Every lane is a register less, but it has to be taken out behind the loop.
        let mut crowded = None;
        let mut good = |saves: i32| saves > 0 || saves == 0 && *crowded.get_or_insert_with(|| self.crowded());
        let mut twos: Vec<(i32, usize, usize)> = vec![];
        for i in 0..tracks.len() {
            for j in 0..tracks.len() {
                if i == j || tracks[i].shape != tracks[j].shape { continue }
                let saves = self.saves(tracks, &[i, j]);
                if saves >= 0 { twos.push((-saves, i, j)) }
            }
        }
        twos.sort_by_key(|&(saves, i, j)| (saves, i.max(j), i));
        let mut taken = vec![false; tracks.len()];
        twos.retain(|&(_, i, j)| { let free = !taken[i] && !taken[j]; if free { (taken[i], taken[j]) = (true, true) } free });
        let mut all: Vec<Vec<usize>> = vec![];
        while let Some((a, i, j)) = twos.pop() {
            let four = |&(b, k, l): &(i32, usize, usize)| {
                if tracks[i].ty != Ty::F32 || tracks[k].shape != tracks[i].shape { return None }
                let best = [[i, j, k, l], [k, l, i, j]].into_iter().map(|t| (self.saves(tracks, &t), t)).max_by_key(|t| (t.0, t.1[1] < t.1[3]))?;
                (best.0 >= -(a + b)).then_some(best)
            };
            let best = twos.iter().enumerate().filter_map(|(x, t)| Some((four(t)?, x))).max_by_key(|t| t.0.0);
            match best {
                Some(((saves, t), x)) if good(saves) => { twos.remove(x); all.push(t.to_vec()) }
                _ => if good(-a) { all.push(vec![i, j]) }
            }
        }
        all.sort();
        all.into_iter().map(|lanes| Pack { lanes, made: vec![] }).collect()
    }
}

fn row(steady: &[(Value, Place)], l: &[Value]) -> bool {
    let place = |v: Value| steady.iter().find(|s| s.0 == v).map(|s| &s.1);
    l.windows(2).all(|w| match (place(w[0]), place(w[1])) {
        (Some(p), Some(q)) => p.base == q.base && p.index == q.index && p.size == q.size && p.off.wrapping_add(p.size as i64) == q.off,
        _ => false,
    })
}

struct Writer<'a> {
    f: &'a mut Func,
    steady: &'a [(Value, Place)],
    /// What this block took out of vectors, if there is no call in it.
    parts: Vec<Value>,
}
impl Writer<'_> {
    fn node(&mut self, op: Op, ty: Ty) -> Value {
        let v = Value(self.f.nodes.len() as u32);
        self.f.nodes.push(Node { op, ty });
        v
    }
    /// The same in `out`, if it is not there already.
    fn once(&mut self, op: Op, ty: Ty, out: &mut Vec<Value>) -> Value {
        if let Some(&v) = out.iter().find(|v| *self.f.node(**v) == Node { op, ty }) { return v }
        let v = self.node(op, ty);
        out.push(v);
        v
    }
    /// The vector of these values. What it takes goes to `out`.
    fn join(&mut self, l: &[Value], out: &mut Vec<Value>) -> Value {
        if l.len() == 1 { return l[0] }
        // What was just taken out of a vector is one already. Later there may be a call in between.
        let part = |v: Value| match self.f.node(v).op { Op::Half { a, high } if self.parts.contains(&v) => Some((a, high)), _ => None };
        let whole = |a: Value, b: Value| match (part(a), part(b)) { (Some((a, false)), Some((b, true))) if a == b => Some(a), _ => None };
        match *l {
            [a, b] => if let Some(v) = whole(a, b) { return v },
            [a, b, c, d] => if let (Some(a), Some(b)) = (whole(a, b), whole(c, d)) && let Some(v) = whole(a, b) { return v },
            _ => {}
        }
        let ty = self.f.ty(l[0]);
        let ty = if l.len() == 4 { ty.twice().unwrap().twice() } else { ty.twice() }.unwrap();
        let op = if row(self.steady, l) { self.f.node(l[0]).op } else {
            let (a, b) = l.split_at(l.len() / 2);
            Op::Join { a: self.join(a, out), b: self.join(b, out) }
        };
        self.once(op, ty, out)
    }
    /// A new block on the way from `b` by this edge. It keeps the arguments.
    fn split(&mut self, dom: &mut Dom, b: u32, side: usize) -> u32 {
        let new = self.f.blocks.len() as u32;
        let e = edges_mut(&mut self.f.blocks[b as usize].term).nth(side).unwrap();
        let old = std::mem::replace(e, Edge { to: BlockId(new), args: vec![] });
        let to = old.to.0 as usize;
        let loop_depth = self.f.blocks[to].loop_depth;
        self.f.blocks.push(Block { params: vec![], nodes: vec![], term: Term::Jump(old), loop_depth });
        dom.idom.push(b);
        // All other ways to it come from itself. The new block may be on one of those too.
        if let [(e, _)] = self.entries(dom, to as u32)[..] && e == new { dom.idom[to] = new }
        new
    }
    /// The edges to a block that do not come from itself, as in a loop.
    fn entries(&self, dom: &Dom, to: u32) -> Vec<(u32, usize)> {
        let under = |mut b: u32| { while b > 0 && b != to { b = dom.idom[b as usize] } b == to };
        self.f.blocks.iter().enumerate().flat_map(|(b, bl)| bl.term.edges().enumerate().filter(|(_, e)| e.to.0 == to).map(move |(side, _)| (b as u32, side))).filter(|e| !under(e.0)).collect()
    }
    /// A block for what has to be done before `x`: a new one if that is the header of a loop.
    fn before(&mut self, dom: &mut Dom, x: u32) -> u32 {
        let all = self.f.blocks.iter().flat_map(|b| b.term.edges()).filter(|e| e.to.0 == x).count();
        let ways = self.entries(dom, x);
        if ways.len() == all { return x }
        if let [(b, side)] = ways[..] { return self.split(dom, b, side) }
        // All ways in lead through the new one.
        let new = self.f.blocks.len() as u32;
        let Block { params, loop_depth, .. } = &self.f.blocks[x as usize];
        let (tys, loop_depth): (Vec<Ty>, _) = (params.iter().map(|&p| self.f.ty(p)).collect(), *loop_depth);
        let params: Vec<Value> = tys.into_iter().map(|ty| self.node(Op::Param, ty)).collect();
        for (b, side) in ways { edges_mut(&mut self.f.blocks[b as usize].term).nth(side).unwrap().to = BlockId(new) }
        self.f.blocks.push(Block { params: params.clone(), nodes: vec![], term: Term::Jump(Edge { to: BlockId(x), args: params }), loop_depth });
        dom.idom.push(dom.idom[x as usize]);
        dom.idom[x as usize] = new;
        new
    }
    /// Lane `i` of `n` in the vector `a`
    fn lane(&mut self, a: Value, i: usize, n: usize, ty: Ty, out: &mut Vec<Value>) -> Value {
        let a = if n == 4 { self.once(Op::Half { a, high: i >= 2 }, Ty::F32x2, out) } else { a };
        self.once(Op::Half { a, high: i % 2 == 1 }, ty, out)
    }
}

fn write(f: &mut Func, dom: &mut Dom, blocks: &[u32], inside: &[bool], tracks: &[Track], mut packs: Vec<Pack>, steady: &[(Value, Place)]) {
    let mut w = Writer { f, steady, parts: vec![] };
    // The vector of each step, and which lane of it every old value is.
    let mut lane_of: Vec<(Value, usize, usize, usize)> = vec![];
    let mut gone: Vec<Value> = vec![];
    for (n, p) in packs.iter_mut().enumerate() {
        let ty = tracks[p.lanes[0]].ty;
        let ty = if p.lanes.len() == 4 { ty.twice().unwrap().twice() } else { ty.twice() }.unwrap();
        for k in 0..tracks[p.lanes[0]].steps.len() {
            for (i, &t) in p.lanes.iter().enumerate() { lane_of.push((tracks[t].steps[k].0, n, k, i)) }
            let made = match tracks[p.lanes[0]].steps[k].1 {
                Step::Param { .. } => w.node(Op::Param, ty),
                Step::Do { block, of, first, op, loc, .. } => {
                    // What comes from another loop may have been replaced since.
                    let with: Vec<Value> = p.lanes.iter().map(|&t| {
                        let steps = &tracks[t].steps;
                        match w.f.node(steps[k].0).op { Op::Bin { a, b, .. } => if a == steps[of as usize].0 { b } else { a }, _ => unreachable!() }
                    }).collect();
                    let mut out = vec![];
                    let (a, b) = (p.made[of as usize], w.join(&with, &mut out));
                    let (a, b) = if first { (a, b) } else { (b, a) };
                    let v = w.node(Op::Bin { op, a, b, trap: false, loc }, ty);
                    out.push(v);
                    // In the place of the last one everything is there.
                    let nodes = &mut w.f.blocks[block as usize].nodes;
                    let at = p.lanes.iter().map(|&t| nodes.iter().position(|&v| v == tracks[t].steps[k].0).unwrap()).max().unwrap();
                    nodes.splice(at + 1..at + 1, out);
                    gone.extend(p.lanes.iter().map(|&t| tracks[t].steps[k].0));
                    v
                }
            };
            p.made.push(made);
        }
    }
    lane_of.sort_unstable();
    let lane = |v: Value| lane_of.binary_search_by_key(&v, |l| l.0).ok().map(|i| lane_of[i]);
    // Behind the loop each number is taken out in the first block on the way to where it is needed.
    let mut taken: Vec<((u32, Value), Value)> = vec![];
    let mut front: Vec<(u32, Vec<Value>)> = vec![];
    let mut before = std::collections::HashMap::new();
    let mut next = 0;
    // New blocks take arguments along.
    while next < w.f.blocks.len() {
        let b = next;
        next += 1;
        if inside.get(b).is_some_and(|x| *x) { continue }
        let mut needs = vec![];
        let mut note = |v: Value| if lane(v).is_some() { needs.push(v) };
        let bl = &w.f.blocks[b];
        for &v in &bl.nodes { w.f.node(v).op.operands(&w.f.pool, &mut note) }
        for_term(&bl.term, &mut note);
        if needs.is_empty() { continue }
        let mut x = b as u32;
        while !inside.get(dom.idom[x as usize] as usize).is_some_and(|x| *x) { x = dom.idom[x as usize] }
        // If that is the header of another loop, before it
        x = *before.entry(x).or_insert_with(|| w.before(dom, x));
        needs.sort_unstable();
        needs.dedup();
        for &v in &needs {
            if taken.iter().any(|t| t.0 == (x, v)) { continue }
            let (_, p, k, i) = lane(v).unwrap();
            let at = front.iter().position(|f| f.0 == x).unwrap_or_else(|| { front.push((x, vec![])); front.len() - 1 });
            let (a, n, ty) = (packs[p].made[k], packs[p].lanes.len(), w.f.ty(v));
            taken.push(((x, v), w.lane(a, i, n, ty, &mut front[at].1)));
        }
        let new = |v: Value| taken.iter().find(|t| t.0 == (x, v)).map_or(v, |t| t.1);
        let Func { blocks, nodes, pool, .. } = &mut *w.f;
        for &v in &blocks[b].nodes { map_operands(&mut nodes[v.0 as usize].op, pool, new) }
        map_term(&mut blocks[b].term, new);
    }
    for (x, out) in front { w.f.blocks[x as usize].nodes.splice(0..0, out); }
    // The ways out get a block of their own for what they take along.
    for &b in blocks {
        for side in 0..2 {
            let Some(e) = w.f.blocks[b as usize].term.edges().nth(side) else { break };
            if inside.get(e.to.0 as usize).is_some_and(|x| *x) || !e.args.iter().any(|&a| lane(a).is_some()) { continue }
            let mut e = e.clone();
            let mut out = vec![];
            let mut made: Vec<(Value, Value)> = vec![];
            for a in &mut e.args {
                let Some((v, p, k, i)) = lane(*a) else { continue };
                *a = match made.iter().find(|m| m.0 == v) { Some(m) => m.1, None => {
                    let (from, n, ty) = (packs[p].made[k], packs[p].lanes.len(), w.f.ty(v));
                    let l = w.lane(from, i, n, ty, &mut out);
                    made.push((v, l));
                    l
                } };
            }
            let new = w.split(dom, b, side) as usize;
            w.f.blocks[new].nodes = out;
            w.f.blocks[new].term = Term::Jump(e);
        }
    }
    // The arguments of all edges to parameters that are lanes now
    let mut params: Vec<(u32, u32, usize, usize, usize)> = vec![];
    for (n, p) in packs.iter().enumerate() {
        for (i, &t) in p.lanes.iter().enumerate() {
            for (k, s) in tracks[t].steps.iter().enumerate() { if let Step::Param { block, at } = s.1 { params.push((block, at, n, k, i)) } }
        }
    }
    params.sort_unstable();
    let of = |to: u32| &params[params.partition_point(|p| p.0 < to)..params.partition_point(|p| p.0 <= to)];
    // Not in a block with another way on, which may be part of another loop
    for b in 0..w.f.blocks.len() as u32 {
        if inside.get(b as usize).is_some_and(|x| *x) || !matches!(w.f.blocks[b as usize].term, Term::Branch { .. }) { continue }
        for side in 0..2 { if !of(w.f.blocks[b as usize].term.edges().nth(side).unwrap().to.0).is_empty() { w.split(dom, b, side); } }
    }
    for b in 0..w.f.blocks.len() {
        let mut term = std::mem::replace(&mut w.f.blocks[b].term, Term::Unreachable);
        for e in edges_mut(&mut term) {
            let l = of(e.to.0);
            if l.is_empty() { continue }
            let mut out = vec![];
            let mut args: Vec<Value> = e.args.iter().enumerate().filter(|(i, _)| !l.iter().any(|p| p.1 as usize == *i)).map(|a| *a.1).collect();
            for &(_, at, n, k, i) in l {
                if i != 0 { continue }
                let from = e.args[at as usize];
                args.push(if let Some((_, _, m, _)) = lane(from) { packs[n].made[m] } else {
                    let mut lanes = vec![from; packs[n].lanes.len()];
                    for p in l.iter().filter(|p| (p.2, p.3) == (n, k)) { lanes[p.4] = e.args[p.1 as usize] }
                    let nodes = &w.f.blocks[b].nodes;
                    let call = nodes.iter().any(|&v| mem::is_call(&w.f.node(v).op, w.f.ty(v)));
                    w.parts = if call { vec![] } else { nodes.iter().copied().filter(|&v| matches!(w.f.node(v).op, Op::Half { .. })).collect() };
                    // Loads of the loop may be done again only there.
                    let steady = std::mem::replace(&mut w.steady, if inside.get(b).is_some_and(|x| *x) { steady } else { &[] });
                    let v = w.join(&lanes, &mut out);
                    w.steady = steady;
                    v
                });
            }
            e.args = args;
            w.f.blocks[b].nodes.extend(out);
        }
        w.f.blocks[b].term = term;
    }
    let mut to = params.iter().map(|p| p.0).collect::<Vec<_>>();
    to.dedup();
    for b in to {
        let l = of(b);
        let mut at = 0;
        let bl = &mut w.f.blocks[b as usize];
        bl.params.retain(|_| { at += 1; !l.iter().any(|p| p.1 == at - 1) });
        bl.params.extend(l.iter().filter(|p| p.4 == 0).map(|p| packs[p.2].made[p.3]));
    }
    for &b in blocks { w.f.blocks[b as usize].nodes.retain(|v| !gone.contains(v)) }
}
