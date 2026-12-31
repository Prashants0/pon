//! The optimizer's representation: SSA over a control-flow graph, with block
//! parameters instead of phi nodes. `pon_opt` produces it, `pon_emit` consumes it.
pub mod interp;
pub mod ir;
pub mod mem;
pub mod verify;

use pon_ir::{BinOp, BitOp, CFn, CmpOp, FloatOp, Pos, Promise, Slot, SlotId, SymId, Table, Ty};
use std::sync::Arc;
pub use pon_ir::BlockId;

/// Index into `Func::nodes`. Usable wherever its definition dominates.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, PartialOrd, Ord)]
pub struct Value(pub u32);

/// A source position that survives inlining.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Loc { pub func: SymId, pub pos: Pos }

/// Postfix lane expression. A, B and C read consecutive lanes from the
/// corresponding operand. Next and Skip read A shifted by one or two lanes.
/// Index starts at C. What a shift takes from the scalar before it is a constant. Each operation covers up to four 16-byte packets, or eight for indexed sums.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Lane { End, A, B, C, Next, Skip, ScalarB, ScalarC, Index, Add, Sub, Mul, Div, And, Or, Xor, Shl, Shr }

impl Lane {
    pub fn binary(self) -> Option<BinOp> {
        use Lane::*;
        Some(match self {
            Add => BinOp::Add, Sub => BinOp::Sub, Mul => BinOp::Mul, Div => BinOp::Div,
            And => BinOp::And, Or => BinOp::Or, Xor => BinOp::Xor, Shl => BinOp::Shl, Shr => BinOp::Shr, _ => return None,
        })
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Expr(pub [Lane; 7]);

impl Expr {
    /// Is this scalar an operand of each lane, and not only how far one shifts?
    pub fn spreads(self, scalar: Lane) -> bool { self.0.iter().enumerate().any(|(i, x)| *x == scalar && !self.shifts(i + 1)) }
    /// Or is it only that?
    pub fn only_far(self, scalar: Lane) -> bool { self.0.contains(&scalar) && !self.spreads(scalar) }
    fn shifts(self, i: usize) -> bool { matches!(self.0.get(i), Some(Lane::Shl | Lane::Shr)) }
    pub fn valid(self, lane: Ty, store: bool, b: Option<Ty>, c: Option<Ty>) -> bool {
        use Lane::*;
        let mut depth = 0;
        let mut ended = false;
        for (i, x) in self.0.into_iter().enumerate() {
            let far = self.shifts(i + 1);
            if x == End { ended = true; continue }
            if ended { return false }
            if x.binary().is_some() {
                if depth < 2 { return false }
                depth -= 1;
            } else {
                depth += 1;
            }
            let ok = match x {
                B => b == Some(Ty::Usize), C => c == Some(Ty::Usize),
                ScalarB => b == Some(if far { Ty::U64 } else { lane }), ScalarC => c == Some(if far { Ty::U64 } else { lane }),
                Index => lane == Ty::Usize && c == Some(lane) && !self.0.contains(&ScalarC),
                Next | Skip => !store,
                Div => lane.is_float(), Mul => lane.bits() <= 32 || lane == Ty::F64,
                And | Or | Xor => lane.is_int(),
                // x86-64 has none for lanes of 8 bits, nor one that keeps the sign of 64.
                Shl | Shr => lane.is_int() && lane.bits() >= 16 && (x == Shl || lane != Ty::I64) && i > 0 && matches!(self.0[i - 1], ScalarB | ScalarC),
                _ => true,
            };
            if !ok { return false }
        }
        depth == 1 && (lane.is_int() || store && lane.is_float())
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Packet { Sum, Count(CmpOp), Min, Max, Copy, Fill }

/// Can `Packet::Sum` add up numbers of type `lane` as numbers of the wider type `out`?
pub fn widens(lane: Ty, out: Ty) -> bool { lane.is_int() && out.is_int() && matches!(lane.bits(), 8 | 16 | 32) && matches!(out.bits(), 32 | 64) && lane.bits() < out.bits() }
/// How many packets one after the other the back ends add up at once then
pub fn packets(lane: Ty) -> usize { if lane == Ty::U32 { 8 } else { 4 } }

impl Packet {
    pub fn stores(self) -> bool { matches!(self, Self::Copy | Self::Fill) }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Op {
    /// Listed in exactly one `Block::params`.
    Param,
    /// Bits above the type's width are zero.
    Const(u64),
    /// Same meaning as `pon_ir::Inst::Bin`: node type = operand type, the right
    /// operand of a shift is U64, Div and Rem always check their operands.
    Bin { op: BinOp, a: Value, b: Value, trap: bool, loc: Loc },
    /// Node type is Bool; the comparison uses the type of `a`.
    Cmp { op: CmpOp, a: Value, b: Value },
    Not(Value),
    Neg { a: Value, trap: bool, loc: Loc },
    /// From the type of the operand to the type of the node, as Rust `as`.
    Cast(Value),
    /// The same bytes as a decimal instead of a whole number, or the other way around. One of the two types is F32 or F64, the
    /// other a number of that size (no Bool).
    Bits(Value),
    /// `cond ? a : b`; both sides are always evaluated.
    Select { cond: Value, a: Value, b: Value },
    /// Upper half of the double-width product, signed or unsigned by node type; 32 or 64 bits.
    MulHi { a: Value, b: Value },
    /// Like Bin Div/Rem, but the optimizer has proved that the divisor is not
    /// zero and that MIN / -1 cannot happen. Never traps.
    DivUnchecked { a: Value, b: Value },
    RemUnchecked { a: Value, b: Value },
    Float { op: FloatOp, a: Value },
    /// Fused multiply-add: `a * b + c` with a single rounding (`F32` or `F64`).
    Fma { a: Value, b: Value, c: Value },
    /// Two values side by side, `a` in the lower half: a vector of the type `Ty::twice` of theirs.
    /// Of vectors there are besides this: Load, Store, Neg, Bin and `FloatOp::Sqrt`, which do the same to every number
    /// in them. A vector is used only in the block that makes it, before any call that stands behind it.
    Join { a: Value, b: Value },
    /// One half of a vector.
    Half { a: Value, high: bool },
    /// Unary integer bit operation. LeadingZeros/TrailingZeros/CountOnes have node
    /// type U32; SwapBytes/ReverseBits have the same type as `a`.
    Bit { op: BitOp, a: Value },
    /// Wrapping bit rotation of `a` (any integer) by `b` (`U32`).
    Rotate { left: bool, a: Value, b: Value },
    Call { callee: SymId, args: Args, caller: Loc },
    CallAt { args: Args },
    CallC { f: CFn, args: Args },
    Atomic { op: pon_ir::AtomicOp, ty: Ty, args: Args },
    FnAddr(SymId),
    /// The memory operations mean what they do in `pon_ir::Inst`. The type of a
    /// Load node is what it reads; the type of `a` in Store is what it writes.
    /// A Load must stay below the branches and checks it stood below, unless
    /// its address is a SlotAddr and the read lies inside the slot.
    /// Unlike in the IR, a Load may read bytes that were never written, as long
    /// as the value only goes to Stores and block parameters that do the same.
    SlotAddr(SlotId),
    StrAddr(u32),
    TableAddr(u32),
    Load { addr: Value, off: i32 },
    Store { addr: Value, off: i32, a: Value },
    /// Evaluate bytes in packets of at most 16 bytes, reading a packet before writing it. Unused
    /// operands repeat a to keep Op compact. Without a store, sum the lanes.
    Vector { bytes: u8, e: Expr, store: bool, lane: Ty, a: Value, b: Value, c: Value },
    /// One 16-byte group of contiguous elements of type lane. Read all
    /// inputs before writing. Sum casts each lane to the result type before
    /// wrapping addition. Count compares each lane at a with the scalar b.
    /// Copy and Fill write at a from b (a scalar for Fill).
    Packet { kind: Packet, lane: Ty, a: Value, b: Option<Value> },
    Copy { to: Value, from: Value, size: u32, align: u32 },
    Bounds { index: Value, len: Value, loc: Loc },
    PrintStr(u32),
    PrintVal(Value),
    PrintFixed { a: Value, digits: u32 },
    PrintBytes { addr: Value, len: Value },
    Format { a: Value, debug: bool, buf: Value },
    FormatFixed { a: Value, digits: u32, buf: Value },
    PanicBytes { addr: Value, len: Value, loc: Loc },
}

/// Range in `Func::pool`.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Args { pub start: u32, pub len: u32 }

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Node { pub op: Op, pub ty: Ty }

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Edge { pub to: BlockId, pub args: Vec<Value> }

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum Term {
    Jump(Edge),
    Branch { cond: Value, then: Edge, els: Edge },
    Return(Option<Value>),
    Panic { msg: u32, loc: Loc },
    Unreachable,
}
impl Term {
    pub fn edges(&self) -> impl Iterator<Item = &Edge> {
        let (a, b) = match self {
            Term::Jump(e) => (Some(e), None),
            Term::Branch { then, els, .. } => (Some(then), Some(els)),
            _ => (None, None),
        };
        a.into_iter().chain(b)
    }
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Block {
    pub params: Vec<Value>,
    /// Non-parameter nodes in execution order.
    pub nodes: Vec<Value>,
    pub term: Term,
    pub loop_depth: u32,
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Func {
    pub sym: SymId,
    pub ret: Ty,
    /// May contain dead entries that no block lists.
    pub nodes: Vec<Node>,
    pub pool: Vec<Value>,
    /// Block 0 is the entry; its params are the function's parameters and no
    /// edge targets it. Every block is reachable, in an order where a block
    /// comes after its dominators.
    pub blocks: Vec<Block>,
    /// May contain slots that nothing refers to; they take no room in the frame.
    pub slots: Vec<Slot>,
    /// Those of the IR; `param` counts the parameters of block 0.
    pub promises: Vec<Promise>,
    /// As in the IR, also for what was inlined.
    pub mixes: bool,
    pub strs: Vec<String>,
    pub tables: Vec<Arc<Table>>,
}
impl Func {
    pub fn node(&self, v: Value) -> &Node { &self.nodes[v.0 as usize] }
    pub fn ty(&self, v: Value) -> Ty { self.nodes[v.0 as usize].ty }
    pub fn args(&self, a: Args) -> &[Value] { &self.pool[a.start as usize..(a.start + a.len) as usize] }
}

impl Op {
    /// Call `f` on every operand.
    pub fn operands(&self, pool: &[Value], mut f: impl FnMut(Value)) {
        match *self {
            Op::Param | Op::Const(_) | Op::PrintStr(_) | Op::SlotAddr(_) | Op::StrAddr(_) | Op::TableAddr(_) | Op::FnAddr(_) => {}
            Op::Bin { a, b, .. } | Op::Cmp { a, b, .. } | Op::MulHi { a, b }
            | Op::Rotate { a, b, .. } | Op::DivUnchecked { a, b } | Op::RemUnchecked { a, b } | Op::Join { a, b } => { f(a); f(b) }
            Op::Not(a) | Op::Neg { a, .. } | Op::Cast(a) | Op::Bits(a) | Op::PrintVal(a) | Op::PrintFixed { a, .. }
            | Op::Float { a, .. } | Op::Bit { a, .. } | Op::Half { a, .. } | Op::Load { addr: a, .. } => f(a),
            Op::Store { addr, a, .. } => { f(addr); f(a) }
            Op::Vector { a, b, c, .. } => { f(a); f(b); f(c) }
            Op::Packet { a, b, .. } => { f(a); if let Some(x) = b { f(x) } }
            Op::Copy { to, from, .. } => { f(to); f(from) }
            Op::Bounds { index, len, .. } => { f(index); f(len) }
            Op::PrintBytes { addr, len } | Op::PanicBytes { addr, len, .. } => { f(addr); f(len) }
            Op::Format { a, buf, .. } | Op::FormatFixed { a, buf, .. } => { f(a); f(buf) }
            Op::Select { cond, a, b } => { f(cond); f(a); f(b) }
            Op::Fma { a, b, c } => { f(a); f(b); f(c) }
            Op::Call { args, .. } | Op::CallAt { args } | Op::Atomic { args, .. } | Op::CallC { args, .. } => pool[args.start as usize..(args.start + args.len) as usize].iter().for_each(|v| f(*v)),
        }
    }
    /// Can panic, print, write memory or call: must neither be removed, duplicated
    /// nor reordered against another such node without proof. Takes the
    /// type of the node, because F64 division has no effect. A Load has none either, but what it
    /// reads depends on the writes before it.
    pub fn has_effect(&self, ty: Ty) -> bool {
        match self {
            Op::Bin { op: BinOp::Div | BinOp::Rem, .. } => !ty.is_float(),
            Op::Bin { trap, .. } | Op::Neg { trap, .. } => *trap,
            Op::CallC { f, .. } => !f.is_pure(),
            Op::Vector { store, .. } => *store,
            Op::Packet { kind, .. } => kind.stores(),
            Op::Call { .. } | Op::CallAt { .. } | Op::Atomic { .. } | Op::Store { .. } | Op::Copy { .. } | Op::Bounds { .. }
            | Op::PrintStr(_) | Op::PrintVal(_) | Op::PrintFixed { .. } | Op::PrintBytes { .. }
            | Op::Format { .. } | Op::FormatFixed { .. } | Op::PanicBytes { .. } => true,
            _ => false,
        }
    }
    /// Can write memory that a Load may read.
    pub fn writes(&self) -> bool {
        match self {
            Op::Vector { store, .. } => *store,
            Op::Packet { kind, .. } => kind.stores(),
            Op::Call { .. } | Op::CallAt { .. } | Op::Atomic { .. } | Op::Store { .. } | Op::Copy { .. } | Op::Format { .. } | Op::FormatFixed { .. } => true,
            Op::CallC { f, .. } => !f.is_pure() && !matches!(f, CFn::Memcmp | CFn::Write | CFn::Strtod | CFn::Strtof),
            _ => false,
        }
    }
}
