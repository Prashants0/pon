//! What is known about memory without running the program: the object an address
//! points into, the objects that only the function itself can reach, and whether
//! two accesses may touch the same bytes.
//!
//! An *object* is a slot, a place that a reference parameter makes a promise
//! about, or memory fresh from `malloc`. A value *points into* one if it was
//! made from its address by adding and subtracting. An object is *private* if
//! such values are only used as addresses, here and in the functions they are
//! passed to: then an address of unknown origin does not lead there, and a call
//! reaches it only if it is given the address.
//!
//! The promises are those of the function itself, whose parameters are the ones
//! of block 0. Where tail calls became a loop, the loop has parameters of its
//! own, and passing an address to them ends privacy like storing it does. Of
//! inlined functions no promises are used.
use crate::cfg::*;
use pon_ir::{BinOp, CFn, FORMAT_ROOM, SymId, Ty};
use pon_ssa::interp;
use pon_ssa::{Func, Op, Value};

/// What a called function does with addresses it is given.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Lent {
    pub sym: SymId,
    /// Bits of the parameters whose addresses may be around after the call.
    pub kept: u32,
    /// Parameters and sizes of places that nobody writes during the call.
    pub fixed: Vec<(u32, u32)>,
    /// The parameter and size of the place where the result goes (`Promise::out`).
    pub out: Option<(u32, u32)>,
}

/// An object that is not a slot. `frozen`: nothing writes to it. `out`: nothing was written to it before.
struct Thing { size: u64, frozen: bool, fresh: bool, out: bool }

pub struct Slots {
    raw_access: bool,
    /// For each value the object it points into, or NONE. Slots come first.
    pub of: Vec<u32>,
    pub private: Vec<bool>,
    things: Vec<Thing>,
    slots: usize,
    /// The function's parameters, which cannot point to what it made itself.
    params: Vec<Value>,
    /// See `IrFn::mixes`.
    mixes: bool,
}

/// The object that the result of `op` points into, if that follows from its operands.
pub fn pointee(op: &Op, of: &[u32]) -> u32 {
    match *op {
        Op::SlotAddr(s) => s.0,
        Op::Bin { op: BinOp::Add, a, b, .. } => match (of[a.0 as usize], of[b.0 as usize]) { (s, NONE) | (NONE, s) => s, _ => NONE },
        Op::Bin { op: BinOp::Sub, a, b, .. } if of[b.0 as usize] == NONE => of[a.0 as usize],
        _ => NONE,
    }
}

impl Slots {
    /// Only slots, which are private if nothing but this function's own loads,
    /// stores and copies uses their addresses.
    pub fn new(f: &Func) -> Slots {
        let mut s = Slots { raw_access: f.raw_access, of: vec![NONE; f.nodes.len()], private: vec![true; f.slots.len()], things: vec![], slots: f.slots.len(), params: vec![], mixes: f.mixes };
        if f.slots.is_empty() { return s }
        s.follow(f, |s, op| match op {
            Op::Load { .. } | Op::Copy { .. } | Op::PrintBytes { .. } => {}
            Op::Store { a, .. } => s.escape(a),
            op => op.operands(&f.pool, |u| s.escape(u)),
        });
        for bl in &f.blocks { for_term(&bl.term, |u| s.escape(u)) }
        s
    }
    /// All objects.
    pub fn all(f: &Func, lent: &[Lent]) -> Slots {
        let mut s = Slots { raw_access: f.raw_access, of: vec![NONE; f.nodes.len()], private: vec![true; f.slots.len()], things: vec![], slots: f.slots.len(), params: f.blocks[0].params.clone(), mixes: f.mixes };
        let mut thing = |v: Value, t: Thing| { s.of[v.0 as usize] = s.private.len() as u32; s.private.push(true); s.things.push(t) };
        for p in &f.promises { if let Some(&v) = f.blocks[0].params.get(p.param as usize) { thing(v, Thing { size: p.size as u64, frozen: !p.unique, fresh: false, out: p.out }) } }
        for &v in f.blocks.iter().flat_map(|b| &b.nodes) {
            if let Op::CallC { f: CFn::Malloc | CFn::Calloc | CFn::Realloc, .. } = f.node(v).op { thing(v, Thing { size: 0, frozen: false, fresh: true, out: false }) }
        }
        if s.private.is_empty() { return s }
        s.follow(f, |s, op| match op {
            Op::Load { .. } | Op::Copy { .. } | Op::PrintBytes { .. } | Op::PanicBytes { .. } | Op::Cmp { .. } | Op::CallC { .. } | Op::Format { .. } | Op::FormatFixed { .. } => {}
            Op::Store { a, .. } => s.escape(a),
            Op::Call { callee, args, .. } => {
                let kept = lent.iter().find(|l| l.sym == callee).map_or(!0, |l| l.kept);
                for (i, &a) in f.args(args).iter().enumerate() { if kept >> i & 1 != 0 { s.escape(a) } }
            }
            op => op.operands(&f.pool, |u| s.escape(u)),
        });
        for e in f.blocks.iter().flat_map(|b| b.term.edges()) { e.args.iter().for_each(|&u| s.escape(u)) }
        s
    }
    /// Find what each value points into, and call `other` for operations that do not pass that on.
    fn follow(&mut self, f: &Func, other: impl Fn(&mut Slots, Op)) {
        for &v in f.blocks.iter().flat_map(|b| &b.nodes) {
            let op = f.node(v).op;
            if self.note(v, &op) == NONE || matches!(op, Op::CallC { .. }) { other(self, op) }
        }
    }
    /// The operation that makes `v` is known now, or has changed.
    pub fn note(&mut self, v: Value, op: &Op) -> u32 {
        // Fresh memory is found once.
        if !matches!(op, Op::CallC { .. }) { self.of[v.0 as usize] = pointee(op, &self.of) }
        self.of[v.0 as usize]
    }
    fn escape(&mut self, v: Value) { let s = self.of[v.0 as usize]; if s != NONE { self.private[s as usize] = false } }
    fn thing(&self, id: u32) -> &Thing { &self.things[id as usize - self.slots] }
    fn base(&self, id: u32) -> Base { if (id as usize) < self.slots { Base::Slot(id) } else { Base::Own(id) } }

    /// Can only addresses made from the object's own lead to these bytes?
    fn alone(&self, p: &Place) -> bool {
        match p.base { Base::Slot(s) => self.private[s as usize], Base::Own(s) => p.inside && self.private[s as usize], _ => false }
    }
    /// Is this in a place that a parameter promises to be there, and to be
    /// written, for as long as the function runs? Not if there is an index,
    /// which may be known to be small enough only where the access stands.
    pub fn lasts(&self, p: &Place) -> bool { matches!(p.base, Base::Own(s) if p.inside && p.index == Index::No && !self.thing(s).fresh && !self.thing(s).out) }
    /// May these bytes, which were just read, be written although the program does not do it?
    pub fn writable(&self, p: &Place) -> bool {
        match p.base { Base::Slot(_) => true, Base::Own(s) => p.inside && !self.thing(s).frozen, _ => false }
    }
    fn frozen(&self, p: &Place) -> bool { matches!(p.base, Base::Own(s) if p.inside && self.thing(s).frozen) }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Base { Slot(u32), Own(u32), Text(Value), At(Value) }

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Index { No, Scaled(Value, u64), Other }

/// `size` bytes at `base + index + off`, all modulo 2^64.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Place {
    pub base: Base,
    pub index: Index,
    pub off: i64,
    pub size: u64,
    /// Where the bytes lie, relative to the base, whatever the index is.
    pub span: Option<(i64, i64)>,
    /// Certainly in the object that the base is, not next to it.
    pub inside: bool,
    /// For a load or store: is it of a Usize? Apart from raw accesses a load
    /// finds what was written with the same type, so other stores do not matter
    /// to it. This is used only to keep apart addresses and lengths from all else.
    word: Option<bool>,
}
impl Place {
    /// What a load or store of a `ty` touches. Not for finding out whether a
    /// store can be left out or moved: a place may change its type.
    pub fn of_type(self, ty: Ty) -> Place { Place { word: Some(ty == Ty::Usize), ..self } }
}

/// The value of a computation on constants that nobody has folded yet.
fn constant(f: &Func, v: Value, depth: u32) -> Option<u64> {
    let n = f.node(v);
    match n.op {
        Op::Const(c) => Some(c),
        Op::Bin { op, a, b, .. } if depth > 0 && n.ty.is_int() => interp::bin(op, n.ty, constant(f, a, depth - 1)?, constant(f, b, depth - 1)?, true).ok(),
        Op::Cast(a) if depth > 0 => Some(interp::cast(f.ty(a), n.ty, constant(f, a, depth - 1)?)),
        _ => None,
    }
}
fn known(f: &Func, v: Value) -> Option<i64> { if f.ty(v).bits() == 64 { constant(f, v, 3).map(|c| c as i64) } else { None } }

/// `v` as (x, scale, offset), if it is a multiplication or shift by a constant,
/// and what is multiplied before anything is taken off it.
fn scaled(f: &Func, v: Value) -> Option<(Value, u64, i64, Value)> {
    let (x, scale) = match f.node(v).op {
        Op::Bin { op: BinOp::Shl, a, b, .. } => (a, 1u64 << (known(f, b)? & 63)),
        Op::Bin { op: BinOp::Mul, a, b, .. } => match known(f, b) { Some(c) => (a, c as u64), None => (b, known(f, a)? as u64) },
        _ => return None,
    };
    let (inner, add) = less(f, x);
    Some((inner, scale, add.wrapping_mul(scale as i64), x))
}
/// `v` as another value plus a constant.
fn less(f: &Func, v: Value) -> (Value, i64) {
    if f.ty(v).bits() < 64 { return (v, 0) }
    match f.node(v).op {
        Op::Bin { op: BinOp::Add, a, b, .. } => match known(f, b) { Some(c) => (a, c), None => known(f, a).map_or((v, 0), |c| (b, c)) },
        Op::Bin { op: BinOp::Sub, a, b, .. } => known(f, b).map_or((v, 0), |c| (a, c.wrapping_neg())),
        _ => (v, 0),
    }
}

/// Describe `size` bytes at `addr + off`. `range` tells which numbers a value
/// can be at this point, both ends included, if they are not too large.
pub fn place(f: &Func, s: &Slots, addr: Value, off: i64, size: u64, range: impl Fn(Value) -> Option<(i64, i64)>) -> Place {
    let of = &s.of;
    let mut p = Place { base: Base::At(addr), index: Index::No, off, size, span: None, inside: false, word: None };
    let mut span = Some((0i64, 0i64));
    let mut at = addr;
    let mut index = |i: Value, off: &mut i64| {
        let (x, scale, add, raw) = scaled(f, i).unwrap_or_else(|| { let (x, c) = less(f, i); (x, 1, c, i) });
        *off = off.wrapping_add(add);
        span = span.and_then(|s| {
            let (lo, hi) = range(raw)?;
            let k = i64::try_from(scale).ok()?;
            Some((s.0.checked_add(lo.checked_mul(k)?.checked_sub(add)?)?, s.1.checked_add(hi.checked_mul(k)?.checked_sub(add)?)?))
        });
        Index::Scaled(x, scale)
    };
    for _ in 0..12 {
        let (x, i) = match f.node(at).op {
            Op::Bin { op: BinOp::Add, a, b, .. } => {
                if let Some(c) = known(f, b) { p.off = p.off.wrapping_add(c); at = a; continue }
                if let Some(c) = known(f, a) { p.off = p.off.wrapping_add(c); at = b; continue }
                if of[a.0 as usize] != NONE { (a, b) } else if of[b.0 as usize] != NONE { (b, a) }
                else if scaled(f, b).is_some() { (a, b) } else if scaled(f, a).is_some() { (b, a) } else { break }
            }
            Op::Bin { op: BinOp::Sub, a, b, .. } => match known(f, b) {
                Some(c) => { p.off = p.off.wrapping_sub(c); at = a; continue }
                None => break,
            },
            _ => break,
        };
        let new = index(i, &mut p.off);
        p.index = if p.index == Index::No { new } else { Index::Other };
        at = x;
    }
    let id = of[at.0 as usize];
    p.base = match f.node(at).op {
        Op::SlotAddr(s) => Base::Slot(s.0),
        Op::StrAddr(_) => Base::Text(at),
        Op::TableAddr(n) if f.tables[n as usize].writable.is_empty() => Base::Text(at),
        _ if id == NONE => Base::At(at),
        op => {
            if !matches!(op, Op::Param | Op::CallC { .. }) { p.index = Index::Other; span = None }
            s.base(id)
        }
    };
    p.span = span.and_then(|(lo, hi)| Some((p.off.checked_add(lo)?, p.off.checked_add(hi)?.checked_add(i64::try_from(size).ok()?)?)));
    p.inside = match p.base {
        Base::Slot(_) => true,
        Base::Own(id) => { let t = s.thing(id); t.fresh || p.span.is_some_and(|(lo, hi)| lo >= 0 && hi as u64 <= t.size) }
        _ => false,
    };
    p
}
/// An unknown number of bytes at an address.
fn some(f: &Func, s: &Slots, addr: Value, count: Option<i64>) -> Place {
    let p = place(f, s, addr, 0, count.unwrap_or(0) as u64, |_| None);
    if count.is_some_and(|n| n >= 0) { return p }
    Place { index: Index::Other, span: None, inside: matches!(p.base, Base::Own(id) if s.thing(id).fresh), ..p }
}

/// Are these different fields in an array of structs, whatever the elements are?
/// The base is the same.
fn apart(a: &Place, b: &Place) -> bool {
    let k = match (a.index, b.index) {
        (Index::Scaled(_, j), Index::Scaled(_, k)) if j == k => k,
        (Index::Scaled(_, k), Index::No) | (Index::No, Index::Scaled(_, k)) => k,
        _ => return false,
    };
    // Positions keep their remainder if they do not wrap, or wrap by a multiple of `k`.
    if k == 0 || k > 1 << 31 || !k.is_power_of_two() && (a.span.is_none() || b.span.is_none()) { return false }
    let at = |p: &Place| p.off.rem_euclid(k as i64) as u64;
    let d = (at(b) + k - at(a)) % k;
    d >= a.size && d.saturating_add(b.size) <= k
}

/// May two accesses touch the same byte? One of them is a write.
pub fn overlap(a: &Place, b: &Place, s: &Slots) -> bool {
    match (a.base, b.base) {
        (Base::Text(_), _) | (_, Base::Text(_)) => return false,
        (x, y) if x == y => {}
        (Base::Slot(_), Base::Slot(_) | Base::Own(_)) | (Base::Own(_), Base::Slot(_)) => return false,
        // Fresh memory is no other object, and of a promised place only its own
        // address may be used, or it may not be written.
        (Base::Own(_), Base::Own(_)) => return !(a.inside || b.inside),
        (Base::At(_), Base::At(_)) => return true,
        (Base::At(v), o) | (o, Base::At(v)) => {
            let made_here = match o { Base::Own(id) => s.thing(id).fresh, _ => true };
            return !(s.alone(a) || s.alone(b) || made_here && s.params.contains(&v));
        }
    }
    if a.index == b.index && a.index != Index::Other {
        let d = a.off.wrapping_sub(b.off) as u64;
        return d < b.size || d.wrapping_neg() < a.size;
    }
    if apart(a, b) { return false }
    match (a.span, b.span) { (Some(a), Some(b)) => a.0 < b.1 && b.0 < a.1, _ => true }
}
/// Are these certainly the same bytes?
pub fn same(a: &Place, b: &Place) -> bool {
    a.base == b.base && a.index == b.index && a.index != Index::Other && a.off == b.off && a.size == b.size
}

/// Indexes that the checks passed so far in a block limit to less than a constant.
#[derive(Default)]
pub struct Checked { list: Vec<(Value, i64)> }
impl Checked {
    pub fn pass(&mut self, f: &Func, op: &Op) {
        if let Op::Bounds { index, len, .. } = *op && let Some(n) = known(f, len) && n > 0 { self.list.push((index, n - 1)) }
    }
    pub fn range(&self, f: &Func, v: Value) -> Option<(i64, i64)> {
        if let Some(c) = known(f, v) { return Some((c, c)) }
        // `x & 7` and `x % 8` need no check.
        let own = match f.node(v).op {
            Op::Bin { op: BinOp::And, b, .. } => known(f, b).filter(|&c| c >= 0),
            Op::Bin { op: BinOp::Rem, b, .. } | Op::RemUnchecked { b, .. } if !f.ty(v).is_signed() => known(f, b).filter(|&c| c > 0).map(|c| c - 1),
            _ => None,
        };
        let all = self.list.iter().rev().take(32).filter(|c| c.0 == v).map(|c| c.1);
        all.chain(own).min().map(|hi| (0, hi))
    }
}

// -------------------------------------------------------------------- Writes

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Write {
    At(Place),
    /// Any part of one object.
    Object(u32),
    /// Everything that addresses of unknown origin lead to.
    Shared,
    /// What is still there when a panic has left the function.
    Outside,
    All,
}
impl Write {
    /// Can this change what a load finds at `p`?
    pub fn hits(&self, p: &Place, s: &Slots) -> bool {
        if s.frozen(p) { return false }
        match *self {
            Write::At(w) if !s.raw_access && w.word.is_some() && p.word.is_some() && w.word != p.word && !s.mixes => false,
            Write::At(w) => overlap(&w, p, s),
            Write::Object(id) => s.base(id) == p.base,
            Write::Shared => !matches!(p.base, Base::Text(_)) && !s.alone(p),
            Write::Outside => match p.base {
                Base::Slot(_) | Base::Text(_) => false,
                // Nobody asks for the result of a call that panicked.
                Base::Own(id) => { let t = s.thing(id); !(p.inside && (t.out || t.fresh && s.private[id as usize])) }
                Base::At(_) => true,
            },
            Write::All => !matches!(p.base, Base::Text(_)),
        }
    }
}

/// What a node does to memory: `out` gets what it may touch, whether it reads
/// that, and whether it writes it.
pub fn touches(f: &Func, s: &Slots, lent: &[Lent], op: &Op, ty: Ty, range: impl Fn(Value) -> Option<(i64, i64)>, mut out: impl FnMut(Write, bool, bool)) {
    let count = |v: Value| known(f, v);
    // What cleans up after a panic, here or in a caller, finds memory as it is now.
    if op.can_panic(ty) && pon_ir::cleanup() { out(Write::Outside, true, false) }
    match *op {
        Op::Store { addr, off, a } => out(Write::At(place(f, s, addr, off as i64, f.ty(a).size() as u64, range).of_type(f.ty(a))), false, true),
        Op::Load { addr, off } => out(Write::At(place(f, s, addr, off as i64, ty.size() as u64, range).of_type(ty)), true, false),
        Op::Copy { to, from, size, .. } => {
            out(Write::At(place(f, s, to, 0, size as u64, &range)), false, true);
            out(Write::At(place(f, s, from, 0, size as u64, &range)), true, false);
        }
        // All of the room may be written, however short the text is.
        Op::Format { buf, .. } => out(Write::At(place(f, s, buf, 0, FORMAT_ROOM as u64, range)), false, true),
        Op::FormatFixed { buf, digits, .. } => out(Write::At(place(f, s, buf, 0, FORMAT_ROOM as u64 + digits as u64, range)), false, true),
        // `group` makes these after the last pass that asks; this keeps the order of passes free.
        Op::Vector { e, store, a, b, c, .. } => {
            use pon_ssa::Lane::*;
            out(Write::At(some(f, s, a, Some(if store { 64 } else { 80 }))), true, store);
            for (token, v) in [(B, b), (C, c)] {
                if e.0.contains(&token) { out(Write::At(some(f, s, v, Some(64))), true, false) }
            }
        }
        Op::Packet { kind, a, b, .. } => {
            out(Write::At(some(f, s, a, Some(16))), !kind.stores(), kind.stores());
            if kind.stores() && kind != pon_ssa::Packet::Fill {
                if let Some(x) = b { out(Write::At(some(f, s, x, Some(16))), true, false) }
            }
        }
        Op::PrintBytes { addr, len } | Op::PanicBytes { addr, len, .. } => out(Write::At(some(f, s, addr, count(len))), true, false),
        Op::Call { callee, args, .. } => {
            out(Write::Shared, true, true);
            let fixed = lent.iter().find(|l| l.sym == callee).map_or(&[][..], |l| &l.fixed);
            for (i, &a) in f.args(args).iter().enumerate() {
                let id = s.of[a.0 as usize];
                if id == NONE { continue }
                // The whole object is what the function promises not to change.
                let whole = |size: u32| matches!(f.node(a).op, Op::SlotAddr(s) if f.slots[s.0 as usize].size <= size);
                out(Write::Object(id), true, !fixed.iter().any(|&(p, size)| p == i as u32 && whole(size)));
            }
        }
        Op::CallAt { args } => {
            out(Write::Shared, true, true);
            for &a in f.args(args) { let id = s.of[a.0 as usize]; if id != NONE { out(Write::Object(id), true, true) } }
        }
        Op::Atomic { .. } => out(Write::All, true, true),
        Op::CallC { f: c, args } => {
            let a = f.args(args);
            let mut at = |i: usize, n: Option<i64>, reads, writes| out(Write::At(some(f, s, a[i], n)), reads, writes);
            match c {
                // Unwinding observes the complete state at this point.
                // Carry must not postpone a store across this edge.
                CFn::Landing => out(Write::All, true, false),
                CFn::Memcpy | CFn::Memmove => { at(0, count(a[2]), false, true); at(1, count(a[2]), true, false) }
                CFn::Memset => at(0, count(a[2]), false, true),
                CFn::Memcmp => { at(0, count(a[2]), true, false); at(1, count(a[2]), true, false) }
                CFn::Fcntl => at(2, None, true, true),
                CFn::ExePath => { at(0, None, false, true); at(1, None, true, true) }
                CFn::Confstr => at(1, count(a[2]), false, true),
                CFn::ClockGetTime => at(1, None, false, true),
                CFn::Nanosleep => { at(0, None, true, false); at(1, None, false, true) }
                CFn::Getcwd | CFn::Pipe | CFn::Pipe2 | CFn::ActionsInit | CFn::AttrInit => at(0, None, false, true),
                CFn::Chdir => at(0, None, true, false),
                CFn::AttrDrop | CFn::AttrFlags | CFn::ActionsDup | CFn::ActionsDrop | CFn::ActionsClose | CFn::Poll => at(0, None, true, true),
                CFn::ActionsCwd | CFn::AttrDefault => { at(0, None, true, true); at(1, None, true, false) }
                CFn::Wait => at(1, None, false, true),
                CFn::CloneFile => at(2, None, true, false),
                CFn::CopyFile | CFn::CopyGet | CFn::CopyFree | CFn::Spawn | CFn::PosixSpawn
                | CFn::Fork | CFn::Dup2 | CFn::Execve | CFn::RawExit | CFn::Syscall => out(Write::All, true, true),
                CFn::Read => at(1, count(a[2]), false, true),
                CFn::Stat | CFn::Lstat | CFn::Realpath => { at(0, None, true, false); at(1, None, false, true) }
                CFn::Readlink => { at(0, None, true, false); at(1, count(a[2]), false, true) }
                CFn::Fstat => at(1, None, false, true),
                CFn::Rename => { at(0, None, true, false); at(1, None, true, false) }
                CFn::Linkat => { at(1, None, true, false); at(3, None, true, false) }
                CFn::Openat | CFn::Unlinkat => at(1, None, true, false),
                CFn::Open | CFn::Mkdir | CFn::Unlink | CFn::Rmdir | CFn::Opendir | CFn::Chmod => at(0, None, true, false),
                CFn::Write | CFn::Send => at(1, count(a[2]), true, false),
                CFn::Recv => at(1, count(a[2]), false, true),
                CFn::Bind | CFn::Connect => at(1, count(a[2]), true, false),
                CFn::Accept | CFn::Accept4 | CFn::Getsockname | CFn::Getpeername => { at(1, None, false, true); at(2, Some(4), true, true) }
                CFn::Setsockopt => at(3, count(a[4]), true, false),
                CFn::Getsockopt => { at(3, None, false, true); at(4, Some(4), true, true) }
                CFn::Recvfrom => { at(1, count(a[2]), false, true); at(4, None, false, true); at(5, Some(4), true, true) }
                CFn::Sendto => { at(1, count(a[2]), true, false); at(4, count(a[5]), true, false) }
                CFn::Getaddrinfo => { at(0, None, true, false); at(1, None, true, false); at(2, None, true, false); at(3, Some(8), false, true) }
                CFn::Freeaddrinfo => at(0, None, true, true),
                CFn::Fgetc => at(0, None, true, true),
                CFn::Ungetc => at(1, None, true, true),
                CFn::GetLine => { at(0, None, true, true); at(1, Some(8), false, true) }
                CFn::PosixGetline => { at(0, Some(8), true, true); at(1, Some(8), true, true); at(2, None, true, true) }
                CFn::Getenv => at(0, None, true, false),
                CFn::Strtod | CFn::Strtof => at(0, None, true, false),
                // Freed memory may be written by whoever gets it next.
                CFn::Free | CFn::Realloc => at(0, None, true, true),
                // Another function runs there, or another thread did what this one goes on with.
                CFn::Attempt | CFn::ThreadCreate | CFn::ThreadJoin | CFn::WaitOn | CFn::WakeOn | CFn::Yield | CFn::AtExit => out(Write::All, true, true),
                CFn::Flock | CFn::Funlock | CFn::TryLock if pon_ir::threads() => out(Write::All, true, true),
                CFn::ThreadAttrInit => at(0, None, false, true),
                CFn::ThreadAttrStack | CFn::ThreadAttrDrop => at(0, None, true, true),
                CFn::ThreadName => at(0, None, true, false),
                CFn::ThreadNumber => at(1, None, false, true),
                CFn::KeyCreate => at(0, None, false, true),
                CFn::SigAction | CFn::SigAltStack => out(Write::All, true, true),
                c if c.windows().is_some() => out(Write::All, true, true),
                _ => {}
            }
        }
        _ => {}
    }
}

/// A few writes; when there are more, whole objects or everything.
#[derive(Clone, Default)]
pub struct Writes { pub list: Vec<Write> }
const MOST: usize = 16;
impl Writes {
    pub fn all() -> Writes { Writes { list: vec![Write::All] } }
    pub fn hits(&self, p: &Place, s: &Slots) -> bool { self.list.iter().any(|w| w.hits(p, s)) }
    pub fn add(&mut self, w: Write, s: &Slots) {
        // The private object it is in, and whether it can be anywhere else.
        let parts = |w: &Write| match w {
            Write::At(p) => (match p.base { Base::Slot(id) | Base::Own(id) if s.private[id as usize] => Some(id), _ => None }, !s.alone(p)),
            Write::Object(id) if s.private[*id as usize] => (Some(*id), false),
            _ => (None, true),
        };
        let has = |w: Write| self.list.contains(&w);
        let (id, other) = parts(&w);
        if has(w) || has(Write::All) || w != Write::All && id.is_none_or(|id| has(Write::Object(id))) && (!other || has(Write::Shared)) { return }
        self.list.push(w);
        if self.list.len() <= MOST { return }
        for w in std::mem::take(&mut self.list) {
            let (id, other) = parts(&w);
            let two = if w == Write::All { [Some(w), None] } else { [id.map(Write::Object), other.then_some(Write::Shared)] };
            for w in two.into_iter().flatten() { if !self.list.contains(&w) { self.list.push(w) } }
        }
        if self.list.len() >= MOST { *self = Writes::all() }
    }
}

/// What each block writes.
pub fn blocks(f: &Func, s: &Slots, lent: &[Lent], range: impl Fn(Value) -> Option<(i64, i64)>) -> Vec<Writes> {
    f.blocks.iter().map(|bl| {
        let (mut out, mut checked) = (Writes::default(), Checked::default());
        for &v in &bl.nodes {
            let op = f.node(v).op;
            checked.pass(f, &op);
            if !op.writes() { continue }
            let range = |v| match (range(v), checked.range(f, v)) { (Some(a), Some(b)) => Some((a.0.max(b.0), a.1.min(b.1))), (a, b) => a.or(b) };
            touches(f, s, lent, &op, f.ty(v), range, |w, _, writes| if writes { out.add(w, s) });
        }
        out
    }).collect()
}

/// For each block, what may be written on the way to it from the end of its
/// immediate dominator. Only the blocks in between count, and those are found
/// by going up the dominator tree from each predecessor, adding what is
/// written on the way to each block passed.
pub fn between(s: &Slots, preds: &Preds, dom: &Dom, own: &[Writes]) -> Vec<Writes> {
    let n = own.len();
    let mut out = vec![Writes::default(); n];
    let mut seen = vec![NONE; n];
    // Children before parents, and children of one parent in order.
    let (mut b, mut down) = (0usize, true);
    loop {
        if down && dom.first_child[b] != NONE { b = dom.first_child[b] as usize; continue }
        if b == 0 { return out }
        let up = dom.idom[b];
        if preds.of(b).iter().any(|&e| e / 2 != up) {
            let mut all = Writes::default();
            'edges: for &e in preds.of(b) {
                let mut x = e / 2;
                if x as usize >= b && !dom.dominates(b, x as usize) { all = Writes::all(); break }
                while x != up && seen[x as usize] != b as u32 {
                    seen[x as usize] = b as u32;
                    for &w in &own[x as usize].list { all.add(w, s) }
                    if x as usize != b { for &w in &out[x as usize].list { all.add(w, s) } }
                    if all.list == [Write::All] { break 'edges }
                    x = dom.idom[x as usize];
                }
            }
            out[b] = all;
        }
        (b, down) = if dom.next_child[b] != NONE { (dom.next_child[b] as usize, true) } else { (up as usize, false) };
    }
}

/// Does this take a call in machine code, which few registers survive?
pub fn is_call(op: &Op, ty: Ty) -> bool {
    match op {
        Op::Call { .. } | Op::CallAt { .. } | Op::Atomic { .. } | Op::CallC { .. } | Op::PrintStr(_) | Op::PrintVal(_) | Op::PrintFixed { .. } | Op::PrintBytes { .. }
        | Op::Format { .. } | Op::FormatFixed { .. } | Op::PanicBytes { .. } => true,
        Op::Bin { op: BinOp::Rem, .. } => ty.is_float(),
        _ => false,
    }
}
