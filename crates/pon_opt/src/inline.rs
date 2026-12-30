//! Which calls to replace by the callee's body.
//!
//! Sizes are counted bottom-up: a callee counts with the small functions that
//! will be inlined into it. Looking stops early, so the work for one caller
//! does not depend on the size of the program.
use crate::mem::Lent;
use crate::{HOT, Use};
use pon_ir::{BinOp, CFn, Inst, IrFn, SymId, Term, Ty};

/// Weight a callee may have, by how many loops are around the call, of the function or of those that
/// call it, up to `HOT`. An ordinary operation weighs 1.
const LIMIT: [u32; 3] = [15, 30, 120];
/// The same for a callee with no other call, whose own code goes away. Not in a loop for one with a loop that is
/// only called sometimes, such as to grow a list: it would take the registers of what runs in every turn.
const LIMIT_ONCE: u32 = 200;
/// Extra weight allowed for a call inside a loop, and per constant argument.
const LOOP_BONUS: u32 = 20;
/// Bringing a loop into its caller can expose invariant lengths and addresses.
const LOOP_BODY: u32 = 150;
const LOOP_GROWTH: u32 = 800;
const CONST_BONUS: u32 = 5;
/// Extra weight for one in a loop that mostly works on slots of the caller, such as a state
/// that it takes and returns: as values these need not wait for memory in every turn.
const STATE_BONUS: u32 = 80;
/// Nested loops can pay for a larger callee if it adds no slots or loops.
const NESTED_BONUS: u32 = 70;
/// A callee this small costs no more than the call.
const TINY: u32 = 6;
pub const CALL: u32 = 5;
/// Bytes of slots that a callee may bring along, one alone and all together,
/// and into a function that calls itself. Most slots vanish, but not all.
const FRAME: u32 = 512;
const ALL_FRAMES: u32 = 4096;
const FRAME_IN_RECURSION: u32 = 64;
/// Total weight added to one function: this, by how deep in loops it is called, plus its own weight.
const GROWTH: [u32; 3] = [50, 200, 1500];
const MAX_GROWTH: u32 = 5000;
/// Bodies longer than this are rejected without reading them.
pub const MAX_INSTS: usize = 500;
/// The same for finding out what they do with addresses.
const MAX_LENT_INSTS: usize = 2000;
const MAX_BLOCKS: usize = 80;
/// A chain of iterators is one function in another for each step.
pub const MAX_DEPTH: usize = 24;
/// Bodies looked at for one caller.
const MAX_LOOKS: usize = 200;

#[derive(Clone, Copy)]
struct Info<'a> {
    sym: SymId,
    body: Option<&'a IrFn>,
    weight: u32,
    /// The part of the weight that reads and writes slots and parameters. It
    /// goes away if those are slots of the caller that become variables.
    memory: u32,
    /// The same for its own slots, most of which become variables wherever it goes.
    own: u32,
    /// Bytes of slots.
    frame: u32,
    has_loop: bool,
    /// Always panics, exits or runs forever.
    no_return: bool,
}
const NEVER: u32 = u32::MAX;

pub struct Inliner<'a, 'b> {
    lookup: &'b dyn Fn(SymId) -> Option<&'a IrFn>,
    uses: Option<&'b dyn Fn(SymId) -> Use>,
    /// How deep in loops the root is called.
    heat: u8,
    /// The root may be called again before it returns. Then one frame for several functions of the
    /// circle saves stack, but no call may bring along much of its own.
    recursive: bool,
    seen: Vec<Info<'a>>,
    seen_map: crate::cfg::Map<u32>,
    pub lent: Vec<Lent>,
    pub consulted: Vec<SymId>,
    consulted_set: crate::cfg::Map<()>,
    /// Functions being inlined into each other, outermost first.
    pub stack: Vec<SymId>,
    /// Is the call at hand, or one of those of `stack`, one that its caller does not always make?
    pub sometimes: bool,
    /// The call is in code that runs only after a panic.
    pub cleans: bool,
    left: u32,
    // Keep some room for small slot accessors even when
    // initialization has used the ordinary budget.
    reserve: u32,
    loop_reserve: u32,
    frames: u32,
    on: bool,
    /// Whether tail recursion becomes a loop, and with overflow checks or not.
    tail: Option<bool>,
}

/// Weight of one instruction; copies and constants usually vanish.
pub fn weight(i: &Inst) -> u32 {
    match i {
        Inst::Const { .. } | Inst::Checked | Inst::Get(_) | Inst::Set(..) | Inst::SlotAddr(_) => 0,
        Inst::Call { .. } | Inst::CallAt { .. } | Inst::Atomic { .. } | Inst::CallC { .. } | Inst::PrintVal { .. } | Inst::PrintStr(_) | Inst::PrintFixed { .. } | Inst::PrintBytes { .. }
        | Inst::Format { .. } | Inst::FormatFixed { .. } | Inst::PanicBytes { .. }
        | Inst::Bin { op: BinOp::Rem, ty: Ty::F32 | Ty::F64, .. } => CALL,
        Inst::Copy { size, .. } => 1 + (size / 16).min(100),
        Inst::Bounds { .. } => 2,
        _ => 1,
    }
}

/// The instructions that run only after a panic: they do not count, as they run once at most and
/// are kept away from the rest. Empty if there are none.
pub fn after_panics(f: &IrFn) -> Vec<bool> {
    let lands = |b: &pon_ir::Block| matches!(b.term, Term::Branch { cond, .. } if matches!(f.insts[cond.0 as usize], Inst::CallC { f: CFn::Landing, .. }));
    if !pon_ir::cleanup() || !f.blocks.iter().any(lands) { return vec![] }
    let mut after = vec![true; f.insts.len()];
    let (mut seen, mut open) = (vec![false; f.blocks.len()], vec![0]);
    while let Some(b) = open.pop() {
        if std::mem::replace(&mut seen[b as usize], true) { continue }
        let bl = &f.blocks[b as usize];
        after[bl.start as usize..bl.end as usize].fill(false);
        match &bl.term {
            Term::Jump(t) => open.push(t.0),
            Term::Branch { cond, then, els } => {
                if lands(bl) { after[cond.0 as usize] = true } else { open.push(then.0) }
                open.push(els.0);
            }
            _ => {}
        }
    }
    after
}

impl<'a, 'b> Inliner<'a, 'b> {
    pub fn new(root: &IrFn, lookup: &'b dyn Fn(SymId) -> Option<&'a IrFn>, uses: Option<&'b dyn Fn(SymId) -> Use>, on: bool, tail: Option<bool>) -> Self {
        let mut own = 0u32;
        let mut recursive = false;
        let mut has_call = false;
        let after = after_panics(root);
        for (n, i) in root.insts.iter().enumerate() {
            if let Inst::Call { callee, .. } = i {
                has_call = true;
                recursive |= *callee == root.sym;
            }
            // It may lead anywhere.
            if let Inst::CallAt { .. } = i { (has_call, recursive) = (true, true) }
            if on && !after.get(n).is_some_and(|a| *a) { own = own.saturating_add(weight(i)); }
        }
        let known = uses.map(|u| u(root.sym));
        let heat = known.map_or(HOT, |u| u.heat);
        let mut inliner = Inliner {
            lookup, uses, heat, recursive: false, seen: vec![], seen_map: crate::cfg::Map::default(), lent: vec![],
            consulted: vec![], consulted_set: crate::cfg::Map::default(),
            stack: vec![root.sym], sometimes: false, cleans: false, left: 0, reserve: STATE_BONUS, loop_reserve: LOOP_GROWTH, frames: ALL_FRAMES, on: on && has_call, tail,
        };
        if inliner.on && (recursive || known.map_or_else(|| inliner.reaches_root(root), |u| u.recursive)) {
            inliner.recursive = true;
            inliner.frames = FRAME_IN_RECURSION;
        }
        if inliner.on { inliner.left = (own + GROWTH[inliner.level(0)]).min(MAX_GROWTH) }
        inliner
    }

    /// How much code a call at this depth of loops is worth, from 0 to `HOT`.
    fn level(&self, depth: u32) -> usize { (self.heat as u32 + depth).clamp(self.recursive as u32, HOT as u32) as usize }

    /// Standalone optimization has no shared call graph. Bound the search,
    /// assuming recursion when it cannot be ruled out within the budget.
    fn reaches_root(&mut self, root: &IrFn) -> bool {
        let mut work = vec![root];
        while let Some(f) = work.pop() {
            for inst in &f.insts {
                if matches!(inst, Inst::CallAt { .. }) { return true }
                let Inst::Call { callee, .. } = *inst else { continue };
                if callee == root.sym { return true }
                let before = self.consulted.len();
                self.consult(callee);
                if before == self.consulted.len() { continue }
                if before >= MAX_LOOKS { return true }
                if let Some(next) = (self.lookup)(callee) {
                    if next.insts.len() > MAX_LENT_INSTS { return true }
                    work.push(next);
                }
            }
        }
        false
    }

    fn info(&mut self, sym: SymId, depth: usize) -> Info<'a> {
        if self.seen.len() >= 16 {
            if let Some(&idx) = self.seen_map.get(&(sym.0 as u64)) { return self.seen[idx as usize] }
        } else if let Some(i) = self.seen.iter().find(|i| i.sym == sym) {
            return *i;
        }
        let mut info = Info { sym, body: None, weight: NEVER, memory: 0, own: 0, frame: 0, has_loop: false, no_return: false };
        if depth > MAX_DEPTH || self.seen.len() >= MAX_LOOKS { return info }
        self.consult(sym);
        // Found again while counting itself, a function is recursive.
        let at = self.seen.len();
        self.seen.push(info);
        if self.seen.len() == 16 {
            for (idx, x) in self.seen.iter().enumerate() { self.seen_map.insert(x.sym.0 as u64, idx as u32); }
        } else if self.seen.len() > 16 {
            self.seen_map.insert(sym.0 as u64, at as u32);
        }
        let Some(f) = (self.lookup)(sym) else { return info };
        if f.insts.len() > MAX_INSTS || f.blocks.len() > MAX_BLOCKS { return info }
        if !f.blocks.iter().any(|b| matches!(b.term, Term::Return(_))) { self.seen[at].no_return = true; return self.seen[at] }
        let most = LIMIT[HOT as usize] + LOOP_BODY + 8 * CONST_BONUS;
        let mut total = f.blocks.iter().filter(|b| matches!(b.term, Term::Branch { .. })).count() as u32;
        let mut own_calls = 0;
        let (mut memory, mut own) = (0, 0);
        // Values that are the address of a slot or a parameter.
        let direct = |v: pon_ir::Value| match f.insts[v.0 as usize] { Inst::SlotAddr(_) => true, Inst::Get(l) => l.0 < f.param_count, _ => false };
        let slot = |v: pon_ir::Value| matches!(f.insts[v.0 as usize], Inst::SlotAddr(_));
        let after = after_panics(f);
        for (n, i) in f.insts.iter().enumerate() {
            if after.get(n).is_some_and(|a| *a) {
                own_calls += matches!(i, Inst::Call { callee, .. } if *callee == sym) as usize;
                continue
            }
            total += weight(i);
            match *i {
                Inst::Load { addr, .. } | Inst::Store { addr, .. } if direct(addr) => { memory += 1; own += slot(addr) as u32 }
                Inst::Copy { to, from, .. } if direct(to) && direct(from) => { memory += weight(i); if slot(to) && slot(from) { own += weight(i) } }
                _ => {}
            }
            // The root can be called from here, but never inlined.
            if let Inst::Call { callee, .. } = i {
                if *callee == sym { own_calls += 1; continue }
                if !self.stack.contains(callee) {
                    let inner = self.info(*callee, depth + 1);
                    if inner.weight - inner.own <= LIMIT[HOT as usize] { total = total - CALL + inner.weight; memory += inner.memory; own += inner.own }
                }
            }
            if total - memory > most { return info }
        }
        // Recursion that does not become a loop is left alone.
        if own_calls > 0 && self.tail.is_none_or(|checks| crate::build::tails(f, checks).len() != own_calls) { return info }
        info = Info { sym, body: Some(f), weight: total, memory, own, frame: f.slots.iter().fold(0, |n, s| s.size.saturating_add(n)), has_loop: own_calls > 0 || f.blocks.iter().any(|b| b.loop_depth > 0), no_return: false };
        self.seen[at] = info;
        info
    }

    /// After `choose` said no: is it known that the function never returns?
    pub fn no_return(&self, sym: SymId) -> bool {
        if self.seen.len() >= 16 {
            self.seen_map.get(&(sym.0 as u64)).is_some_and(|&i| self.seen[i as usize].no_return)
        } else {
            self.seen.iter().any(|i| i.sym == sym && i.no_return)
        }
    }

    fn consult(&mut self, sym: SymId) {
        if self.consulted.len() >= 16 {
            if self.consulted_set.insert(sym.0 as u64, ()).is_none() { self.consulted.push(sym) }
        } else if !self.consulted.contains(&sym) {
            self.consulted.push(sym);
            if self.consulted.len() == 16 {
                for &s in &self.consulted { self.consulted_set.insert(s.0 as u64, ()); }
            }
        }
    }

    /// Find out what a function does with the addresses it is given. Returns
    /// the bits of parameters that may be around afterwards: stored, returned,
    /// or passed to a function that keeps them.
    pub fn lend(&mut self, sym: SymId, depth: usize) -> u32 {
        if let Some(l) = self.lent.iter().find(|l| l.sym == sym) { return l.kept }
        // As it stays if the body is not looked at, and until it has been.
        let at = self.lent.len();
        self.lent.push(Lent { sym, kept: !0, fixed: vec![] });
        if depth > MAX_DEPTH || at >= MAX_LOOKS { return !0 }
        self.consult(sym);
        let Some(f) = (self.lookup)(sym) else { return !0 };
        self.lent[at].fixed = f.promises.iter().filter(|p| !p.unique).map(|p| (p.param, p.size)).collect();
        // Nothing of a function is left that could know where its result went, whatever else it does.
        let most = !f.promises.iter().filter(|p| p.out && p.param < 32).fold(0, |m, p| m | 1 << p.param);
        self.lent[at].kept = most;
        if f.insts.len() > MAX_LENT_INSTS || f.param_count > 32 { return most }
        // For each value and local the parameters it may be made from.
        let mut from = vec![0u32; f.insts.len()];
        let mut local: Vec<u32> = (0..f.locals.len() as u32).map(|l| if l < f.param_count { 1 << l } else { 0 }).collect();
        let mut kept = 0;
        for round in 0.. {
            if round == 4 { return most }
            let before = (kept, local.clone());
            for (i, inst) in f.insts.iter().enumerate() {
                let of = |v: &pon_ir::Value| from[v.0 as usize];
                from[i] = match inst {
                    Inst::Get(l) => local[l.0 as usize],
                    Inst::Set(l, a) => { local[l.0 as usize] |= of(a); 0 }
                    Inst::Bin { a, b, .. } | Inst::Rotate { a, b, .. } | Inst::MulHi { a, b, .. } => of(a) | of(b),
                    Inst::Not { a, .. } | Inst::Neg { a, .. } | Inst::Cast { a, .. } | Inst::Bit { a, .. } => of(a),
                    Inst::Store { a, .. } => { kept |= of(a); 0 }
                    Inst::Atomic { args, .. } => { for a in args { kept |= of(a) } 0 }
                    Inst::CallAt { args, .. } => { for a in args { kept |= of(a) } 0 }
                    Inst::CallC { f: CFn::Realloc, args } => { kept |= of(&args[0]); 0 }
                    Inst::Call { callee, args, .. } => {
                        if args.iter().any(|a| of(a) != 0) {
                            let inner = if *callee == sym { kept } else { self.lend(*callee, depth + 1) };
                            for (i, a) in args.iter().enumerate() { if inner >> i & 1 != 0 { kept |= of(a) } }
                        }
                        0
                    }
                    _ => 0,
                };
            }
            for b in &f.blocks { if let Term::Return(Some(v)) = b.term { kept |= from[v.0 as usize] } }
            if before == (kept, local.clone()) { break }
        }
        self.lent[at].kept = kept & most;
        kept & most
    }

    /// The body to use in place of a call, if any.
    /// `slot_arg`: an argument is the address of a slot.
    pub fn choose(&mut self, callee: SymId, const_args: u32, slot_arg: bool, depth: u32) -> Option<&'a IrFn> {
        if !self.on || self.stack.len() > MAX_DEPTH || self.stack.contains(&callee) { return None }
        let i = self.info(callee, 1);
        // A second panic ends the program when it reaches the frame that cleans up, and the callee must
        // have cleaned up its own before that: it needs a frame.
        if self.cleans && i.body.is_some_and(|f| f.insts.iter().any(|i| matches!(i, Inst::CallC { f: CFn::Landing, .. }))) { return None }
        let mut limit = LIMIT[self.level(depth)] + CONST_BONUS * const_args;
        // Only raise the size limit for direct calls to loops. Otherwise a cold
        // path such as growing a buffer can crowd out the hot path.
        let hot_loop = depth > 0 && i.has_loop && self.stack.len() == 1;
        if hot_loop { limit += LOOP_BODY }
        if depth > 0 && !i.has_loop { limit += LOOP_BONUS }
        if i.weight == NEVER || i.frame > self.frames.min(FRAME) { return None }
        if depth > 0 && !i.has_loop && slot_arg && i.memory >= i.weight / 3 { limit += STATE_BONUS }
        else if depth > 1 && !i.has_loop && i.frame == 0 { limit += NESTED_BONUS }
        let weight = i.weight - if slot_arg { i.memory } else { i.own };
        if !(depth > 0 && i.has_loop && self.sometimes) && self.uses.is_some_and(|u| u(callee).once) { limit = limit.max(LIMIT_ONCE) }
        if weight > limit { return None }
        // Promotion is not guaranteed. Charge at least a quarter of the
        // original body even if all of its accesses look promotable.
        let cost = weight.max(i.weight.div_ceil(4)).max(1);
        let extra = cost.saturating_sub(self.left);
        if extra != 0 {
            // A nested iterator may need several small helpers together
            // before its state can be promoted out of memory.
            if depth > 0 && extra <= self.loop_reserve {
                self.loop_reserve -= extra;
            } else if slot_arg && (depth > 1 || !i.has_loop) && extra <= self.reserve {
                self.reserve -= extra;
            } else if cost > TINY || self.left == 0 {
                return None
            }
        }
        self.left = self.left.saturating_sub(cost);
        self.frames -= i.frame;
        i.body
    }
}
