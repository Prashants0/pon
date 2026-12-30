//! Instruction selection: SSA to machine instructions over virtual registers.
//!
//! Blocks and nodes are visited backwards, so every use is seen before the
//! definition. A pure node whose value nobody asked for in a register, because
//! each user folded it into itself, produces no code.
//!
//! Register contents: `u8`, `u16`, `u32` and `bool` values have zero upper
//! bits. `i8` and `i16` are sign-extended to 32 bits, and the upper half of all
//! three smaller signed types is unspecified, as in the first tier's calling
//! convention. 32-bit instructions ignore upper halves, so they look through
//! casts. The result of 8- and 16-bit arithmetic is extended only if a user
//! asks for more than its low bits (`Isel::clean`).
//!
//! Memory: a Load gives its instruction where it stands and is never folded
//! into a user, moved or repeated, so nothing here can carry it past a write
//! or a check. Only the arithmetic for addresses moves.
use crate::cfg::{Cfg, End, pure};
use crate::enc::*;
use crate::NONE;
use pon_ir::*;
use pon_ssa::{Func, Loc, Op, Term, Value};
use std::io::Write;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum K {
    /// `enc` with registers d, a, b, c in bits 0, 5, 16 and 10.
    #[default]
    Op,
    /// d = the constant of vreg d.
    Const,
    /// Conditional branch to trap stub `n`; `a`, if any, is in bits 0-4.
    Trap,
    /// The same for `Bounds`, whose stub needs the index `a` and the length
    /// `b`, or the constants in `traps[n]`.
    Bounds,
    /// A load or store, `enc` being a `mem_op`, at `places[n]`. The value
    /// stored is `c`; NONE is the zero register.
    Slot,
    /// SIMD operation at SSA node n. Nonzero `enc` counts consecutive widening sums.
    Packet,
    /// `copies[n]`, with `a` and `b` the registers of its two places.
    Copy,
    /// `calls[n]`
    Call,
    /// `prints[n]`
    Print,
    /// The prologue may go here.
    Frame,
    // Terminators. Edges are in the Cfg.
    Jump,
    /// Branch to successor 0 if the condition in `enc` (and `a`) holds.
    Branch,
    /// Returns `pool[n]`, if any.
    Ret,
    /// `n` is the message.
    Panic,
    Brk,
}

pub const SETS_FLAGS: u8 = 1;
/// Only sets flags.
pub const COMPARES: u8 = 2;
pub const READS_FLAGS: u8 = 4;
/// Register c is in bits 0-4: the value of a store.
pub const STORES: u8 = 8;
/// x86-64: instruction clobbers fixed GPRs listed in `Isel::clobbers`.
pub const CLOBBERS: u8 = 16;
/// x86-64: two-address instruction preferring `d == a`.
pub const TIED: u8 = 32;

/// Operands are virtual registers or NONE.
#[derive(Clone, Copy, Debug, Default)]
pub struct Mi { pub k: K, pub fl: u8, pub enc: u32, pub d: u32, pub a: u32, pub b: u32, pub c: u32, pub n: u32 }

/// Something that can be computed anywhere from nothing.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Con {
    /// The contents of a register of either kind.
    Num(u64),
    /// Address in a slot.
    Slot(u32, i32),
    /// Address of `Func::strs[n]`.
    Str(u32),
    /// Address of `Func::tables[n]`.
    Table(u32),
    /// Address of a function.
    Func(u32),
}
impl Default for Con { fn default() -> Con { Con::Num(0) } }

/// Operand of a call, print, return or edge: a register, or a constant if `v`
/// is NONE. `float`: it is an F64.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Arg { pub v: u32, pub float: bool, pub c: Con }

/// `more` is the third argument of `FormatF64`, or says which of `traps` has
/// the location for `PanicBytes`. Without a target, a nonzero `more` is an atomic node index plus one.
/// Otherwise the last argument is the address to call.
#[derive(Clone, Copy, Debug)]
pub struct Call { pub target: Option<Target>, pub at: u32, pub len: u32, pub more: u32 }
impl Call {
    /// The calls of the heap overwrite, but for d registers, only their arguments and result, x0 and x1.
    pub fn is_light(&self) -> bool { matches!(self.target, Some(Target::Runtime(Runtime::Malloc | Runtime::Realloc | Runtime::Free))) }
    /// Calls `g` with the arguments and the registers they go to: x0-x7 and,
    /// counted by themselves, `FLOAT` + d0-d7.
    pub fn args(&self, pool: &[Arg], g: impl FnMut(Arg, u32)) {
        self.args_for(false, pool, g);
    }
    /// Target-aware argument register assignment. On x86-64, integer args 0..5 go to
    /// System V GPRs, 6..7 and `CallAt`'s trailing function pointer yield `NONE`, and
    /// floats go to `FLOAT + 0..7`.
    pub fn args_for(&self, x64: bool, pool: &[Arg], mut g: impl FnMut(Arg, u32)) {
        let slice = &pool[self.at as usize..(self.at + self.len) as usize];
        if !x64 {
            // The other arguments of these are filled in later.
            let mut x = match self.target { Some(Target::Runtime(Runtime::PrintBytes)) => 1, Some(Target::Runtime(Runtime::PanicBytes)) => 4, _ => 0 };
            let mut d = FLOAT;
            for a in slice {
                let n = if a.float { &mut d } else { &mut x };
                g(*a, *n);
                *n += 1;
            }
            return;
        }
        let is_call_at = self.target.is_none() && self.more == 0;
        let call_len = if is_call_at { slice.len() - 1 } else { slice.len() };
        let mut x = match self.target { Some(Target::Runtime(Runtime::PanicBytes)) => 4, _ => 0 };
        let mut d = FLOAT;
        for a in &slice[..call_len] {
            if a.float {
                g(*a, d);
                d += 1;
            } else {
                let reg = if x < 6 { crate::x64::INT_ARG_REGS[x] } else { NONE };
                g(*a, reg);
                x += 1;
            }
        }
        if is_call_at {
            g(slice[call_len], NONE);
        }
    }
}
/// One printf. If argument k is an F64 it is the only one, and a NaN is
/// printed with the format `nan`.
#[derive(Clone, Debug)]
pub struct Print { pub fmt: Vec<u8>, pub nan: Vec<u8>, pub at: u32, pub tys: Vec<Ty> }
/// `args` are the index and length for `T_BOUNDS`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Trap { pub kind: u32, pub loc: Loc, pub args: [Arg; 2] }
/// `off` bytes into a slot, or from the address in a register if `slot` is NONE.
#[derive(Clone, Copy, Debug)]
pub struct Place { pub slot: u32, pub off: i64 }
#[derive(Clone, Copy, Debug)]
pub struct Copy { pub to: Place, pub from: Place, pub size: u32 }

/// Register numbers of this back end: x0-x30 are 0-30, d0-d31 follow from here.
pub const FLOAT: u32 = 32;
/// `con` counts only if `is_const`. `wide`: 16 bytes, which need two places on the stack one after the other.
#[derive(Clone, Copy, Debug)]
pub struct Vreg { pub con: Con, pub is_const: bool, pub float: bool, pub wide: bool }

/// Half-open range of `Isel::code`.
#[derive(Clone, Copy, Debug, Default)]
pub struct Span { pub start: u32, pub end: u32 }

#[derive(Clone, Copy)]
struct ConstUse { v: u32, block: u32, at_block: u32, at: u32 }

/// Marks the zero register as an operand.
const ZERO: u32 = NONE - 1;
const MAX_PRINT_ARGS: usize = 8;

// Trap numbers: indices into `pon_codegen::TRAP_MESSAGES`.
const T_ADD: u32 = 0;
const T_SUB: u32 = 1;
const T_MUL: u32 = 2;
const T_DIV_ZERO: u32 = 3;
const T_DIV: u32 = 4;
const T_REM_ZERO: u32 = 5;
const T_REM: u32 = 6;
const T_SHL: u32 = 7;
const T_SHR: u32 = 8;
const T_NEG: u32 = 9;
/// Not a number for `Runtime::Panic`: goes to `Runtime::PanicBounds`.
pub const T_BOUNDS: u32 = 10;
/// Larger copies are left to memcpy.
const MAX_INLINE_COPY: u32 = 256;
/// Most entries looked at to find a constant again.
const LOOK_BACK: usize = 16;

/// A condition that has been evaluated.
#[derive(Clone, Copy)]
enum Cond {
    Flags(u32),
    /// The register is (not, for false) zero.
    Zero(u32, bool, bool),
    /// The bit is set (clear, for false).
    Bit(u32, u32, bool),
}

#[derive(Default)]
pub struct Isel {
    pub linux: bool,
    pub expressions: bool,
    /// Some register holds 16 bytes.
    pub vectors: bool,
    /// Final code, in layout order.
    pub code: Vec<Mi>,
    /// Per block.
    pub spans: Vec<Span>,
    pub vregs: Vec<Vreg>,
    pub pool: Vec<Arg>,
    pub calls: Vec<Call>,
    pub prints: Vec<Print>,
    pub traps: Vec<Trap>,
    pub places: Vec<Place>,
    pub copies: Vec<Copy>,
    /// Slots that need room in the frame.
    pub slot_used: Vec<bool>,
    /// Per block and successor: range in `edge_moves`.
    pub edges: Vec<[Span; 2]>,
    /// (parameter, argument)
    pub edge_moves: Vec<(u32, Arg)>,
    /// Virtual registers of the function's parameters, or NONE if unused, and
    /// where they arrive.
    pub params: Vec<(u32, u32)>,
    /// Virtual register of each value, or NONE.
    pub vreg_of: Vec<u32>,
    /// x86-64: sorted `(inst_index, gpr_clobber_mask)` for non-call instructions (empty on ARM64).
    pub clobbers: Vec<(u32, u32)>,
    /// x86-64: operation descriptors indexed by `Mi::enc` for `K::Op` (empty on ARM64).
    pub x64_ops: Vec<crate::x64::XOp>,

    uses: Vec<u32>,
    def_block: Vec<u32>,
    block_depth: Vec<u32>,
    /// Backwards code of all blocks, and where each block's is.
    rev: Vec<Mi>,
    rev_spans: Vec<Span>,
    term_at: Vec<u32>,
    /// Forward code of the current node.
    t: Vec<Mi>,
    consts: Vec<ConstUse>,
    const_of: Vec<u32>,
    touched: Vec<u32>,
    /// Constants that are no node of their own.
    extra: Vec<(Con, bool, u32)>,
    /// Someone needs this value extended as its type demands, not only its low bits.
    clean: Vec<bool>,
    /// Loads of signed integers that extend to 64 bits, for the sake of a cast.
    wide: Vec<bool>,
    inserts: Vec<(u32, u32, u32)>,
    printed: Vec<bool>,
    cur: u32,
    depth: u32,
}

/// What a block that ends in a return gives back, or NONE.
fn returned(f: &Func, cfg: &Cfg, b: u32) -> u32 {
    let x = &cfg.blocks[b as usize];
    if x.copied { x.ret } else if let Term::Return(Some(v)) = f.blocks[b as usize].term { v.0 } else { NONE }
}

fn width_mask(x: bool) -> u64 { if x { !0 } else { 0xFFFF_FFFF } }
/// What a register holds for a constant of an integer type or Bool.
fn canon(ty: Ty, c: u64) -> u64 {
    match ty { Ty::I8 => c as i8 as i32 as u32 as u64, Ty::I16 => c as i16 as i32 as u32 as u64, _ => c }
}
/// Does the node become a call?
pub fn is_call(f: &Func, v: Value) -> bool {
    let n = f.node(v);
    match n.op {
        Op::Call { .. } | Op::CallAt { .. } | Op::Atomic { .. } | Op::CallC { .. } | Op::PrintStr(_) | Op::PrintVal(_) | Op::PrintFixed { .. } | Op::PrintBytes { .. }
        | Op::Format { .. } | Op::FormatFixed { .. } | Op::PanicBytes { .. } => true,
        Op::Bin { op: BinOp::Rem, .. } => n.ty.is_float(),
        Op::Copy { size, .. } => size > MAX_INLINE_COPY,
        _ => false,
    }
}
fn width(x: bool) -> u32 { if x { 64 } else { 32 } }
/// Integers smaller than a register.
fn small(ty: Ty) -> bool { matches!(ty.bits(), 8 | 16) }
fn sext(x: bool, c: u64) -> i64 { if x { c as i64 } else { c as u32 as i32 as i64 } }
fn swap(op: CmpOp) -> CmpOp {
    match op { CmpOp::Lt => CmpOp::Gt, CmpOp::Le => CmpOp::Ge, CmpOp::Gt => CmpOp::Lt, CmpOp::Ge => CmpOp::Le, o => o }
}
fn cond_code(op: CmpOp, signed: bool) -> u32 {
    match (op, signed) {
        (CmpOp::Eq, _) => EQ, (CmpOp::Ne, _) => NE,
        (CmpOp::Lt, true) => LT, (CmpOp::Le, true) => LE, (CmpOp::Gt, true) => GT, (CmpOp::Ge, true) => GE,
        (CmpOp::Lt, false) => LO, (CmpOp::Le, false) => LS, (CmpOp::Gt, false) => HI, (CmpOp::Ge, false) => HS,
    }
}
/// The condition for F64 after fcmp. An unordered result sets C and V, which
/// makes all of these false but NE. A condition is inverted by flipping bit 0,
/// which is exact: the opposite of `lt` (MI) is PL, true if unordered. What
/// must never be done is to replace `!(a < b)` by `a >= b`.
fn float_code(op: CmpOp) -> u32 {
    match op { CmpOp::Eq => EQ, CmpOp::Ne => NE, CmpOp::Lt => MI, CmpOp::Le => LS, CmpOp::Gt => GT, CmpOp::Ge => GE }
}
/// Flags for which condition `cc` holds.
fn nzcv_for(cc: u32) -> u32 { [4, 0, 2, 0, 8, 0, 1, 0, 2, 0, 0, 8, 0, 4][cc as usize] }
/// Is `m` a run of ones starting at bit 0? Returns its length.
fn low_ones(m: u64) -> Option<u32> { (m != 0 && m & m.wrapping_add(1) == 0).then(|| m.count_ones()) }
/// An immediate for ADD/SUB, or, with `true`, for the opposite operation.
fn add_imm_of(c: u64, x: bool) -> Option<(u32, bool)> {
    let neg = c.wrapping_neg() & width_mask(x);
    arith_imm(c).map(|i| (i, false)).or_else(|| arith_imm(neg).map(|i| (i, true)))
}
/// ADD<->SUB, ADDS<->SUBS
fn flip(op: u32) -> u32 { op ^ 0x4000_0000 }

impl Isel {
    pub fn run(&mut self, f: &Func, cfg: &Cfg, frame: Option<u32>) {
        self.start(f, cfg);
        self.expressions = false;
        for b in (0..cfg.blocks.len() as u32).rev() {
            if cfg.blocks[b as usize].rpo != NONE { self.block(f, cfg, b); }
        }
        let mut next = [0, FLOAT];
        for p in &f.blocks[0].params {
            let n = &mut next[f.ty(*p).is_float() as usize];
            self.params.push((self.vreg_of[p.0 as usize], *n));
            *n += 1;
        }
        self.place_consts(cfg);
        self.lay_out(cfg, frame);
    }

    fn start(&mut self, f: &Func, cfg: &Cfg) {
        self.vectors = false;
        let (n, blocks) = (f.nodes.len(), cfg.blocks.len());
        self.code.clear();
        self.vregs.clear();
        self.pool.clear();
        self.calls.clear();
        self.prints.clear();
        self.traps.clear();
        self.places.clear();
        self.copies.clear();
        self.extra.clear();
        self.edge_moves.clear();
        self.params.clear();
        self.clobbers.clear();
        self.x64_ops.clear();
        self.rev.clear();
        self.consts.clear();
        self.inserts.clear();
        self.t.clear();
        self.touched.clear();
        fn reset<T: Clone>(v: &mut Vec<T>, n: usize, x: T) { v.clear(); v.resize(n, x); }
        reset(&mut self.spans, blocks, Span::default());
        reset(&mut self.rev_spans, blocks, Span::default());
        reset(&mut self.term_at, blocks, 0);
        reset(&mut self.edges, blocks, [Span::default(); 2]);
        reset(&mut self.vreg_of, n, NONE);
        reset(&mut self.uses, n, 0);
        reset(&mut self.def_block, n, 0);
        reset(&mut self.const_of, n, NONE);
        reset(&mut self.printed, n, false);
        reset(&mut self.clean, n, false);
        reset(&mut self.wide, n, false);
        reset(&mut self.slot_used, f.slots.len(), false);
        self.block_depth.clear();
        self.block_depth.extend(cfg.blocks.iter().map(|b| b.depth));
        for (b, bl) in f.blocks.iter().enumerate() {
            if cfg.blocks[b].rpo == NONE { continue; }
            for &v in &bl.params { self.def_block[v.0 as usize] = b as u32; }
            for &v in &bl.nodes {
                self.def_block[v.0 as usize] = b as u32;
                let uses = &mut self.uses;
                f.node(v).op.operands(&f.pool, |u| uses[u.0 as usize] += 1);
                if let Some(l) = wide_source(f, v) { self.wide[l.0 as usize] = true; }
            }
        }
        for &b in &cfg.rpo {
            match cfg.blocks[b as usize].end {
                End::Branch => if let Term::Branch { cond, .. } = f.blocks[b as usize].term { self.uses[cond.0 as usize] += 1; },
                End::Ret => { let v = returned(f, cfg, b); if v != NONE { self.uses[v as usize] += 1; } }
                _ => {}
            }
            for k in 0..cfg.succs(b).len() { for v in cfg.args(f, b, k) { self.uses[v.0 as usize] += 1; } }
        }
    }

    // ------------------------------------------------------------ Blocks

    fn block(&mut self, f: &Func, cfg: &Cfg, b: u32) {
        let x = cfg.blocks[b as usize];
        self.cur = b;
        self.depth = x.depth;
        let start = self.rev.len() as u32;
        let own = (b as usize) < f.blocks.len();
        for k in 0..cfg.succs(b).len() {
            let from = self.edge_moves.len() as u32;
            let args = cfg.args(f, b, k);
            for (i, &a) in args.iter().enumerate() {
                let p = f.blocks[x.succ[k] as usize].params[i];
                if self.uses[p.0 as usize] == 0 { continue; }
                let (p, a) = (self.vreg(f, p), self.arg(f, a));
                self.edge_moves.push((p, a));
            }
            self.edges[b as usize][k] = Span { start: from, end: self.edge_moves.len() as u32 };
        }
        match x.end {
            End::Jump => self.push(K::Jump, 0, NONE, NONE, 0),
            End::Branch => {
                let Term::Branch { cond, .. } = f.blocks[b as usize].term else { unreachable!() };
                if matches!(f.node(cond).op, Op::CallC { f: CFn::Landing, .. }) {
                    self.push(K::Branch, 0, NONE, NONE, 0);
                } else {
                    let c = self.cond(f, cond, false, false, 0);
                    let (enc, a, fl) = match c {
                        Cond::Flags(cc) => (b_cond(cc), NONE, READS_FLAGS),
                        Cond::Zero(v, x, true) => (cbz(x, 0), v, 0),
                        Cond::Zero(v, x, false) => (cbnz(x, 0), v, 0),
                        Cond::Bit(v, bit, set) => (tbz(set, bit), v, 0),
                    };
                    self.push(K::Branch, enc, a, NONE, 0);
                    self.t.last_mut().unwrap().fl = fl;
                }
            }
            End::Ret => {
                let v = returned(f, cfg, b);
                let n = if v == NONE { NONE } else {
                    let a = self.arg(f, Value(v));
                    self.pool.push(a);
                    self.pool.len() as u32 - 1
                };
                self.push(K::Ret, 0, NONE, NONE, n);
            }
            End::Panic => {
                let Term::Panic { msg, loc } = f.blocks[b as usize].term else { unreachable!() };
                self.traps.push(Trap { kind: msg, loc, args: NO_ARGS });
                self.push(K::Panic, 0, NONE, NONE, self.traps.len() as u32 - 1);
            }
            End::Brk => self.push(K::Brk, brk(1), NONE, NONE, 0),
        }
        self.flush(cfg);
        self.term_at[b as usize] = self.rev.len() as u32;
        if own {
            for i in (0..f.blocks[b as usize].nodes.len()).rev() {
                let v = f.blocks[b as usize].nodes[i];
                if self.vreg_of[v.0 as usize] == NONE && pure(f, v) || matches!(f.node(v).op, Op::Const(_) | Op::SlotAddr(_) | Op::StrAddr(_) | Op::TableAddr(_) | Op::FnAddr(_)) { continue; }
                self.node(f, v, i);
                self.flush(cfg);
            }
        }
        self.rev_spans[b as usize] = Span { start, end: self.rev.len() as u32 };
    }

    fn flush(&mut self, cfg: &Cfg) {
        self.rev.extend(self.t.drain(..).rev());
        for c in self.touched.drain(..) {
            let c = &mut self.consts[c as usize];
            c.at = self.rev.len() as u32;
            c.block = cfg.common_dom(c.block, self.cur);
        }
    }

    /// Constants go to the last place that dominates all their uses and is in no loop.
    fn place_consts(&mut self, cfg: &Cfg) {
        for c in &self.consts {
            let mut b = c.block;
            while cfg.blocks[b as usize].depth != 0 && !cfg.blocks[c.block as usize].cold { b = cfg.blocks[b as usize].idom; }
            let at = if b == c.at_block { c.at } else { self.term_at[b as usize] };
            self.inserts.push((b, at, c.v));
        }
        self.inserts.sort_unstable();
    }

    fn lay_out(&mut self, cfg: &Cfg, frame: Option<u32>) {
        for &b in &cfg.order {
            let start = self.code.len() as u32;
            if frame == Some(b) { self.code.push(Mi { k: K::Frame, d: NONE, a: NONE, b: NONE, c: NONE, ..Mi::default() }); }
            let from = self.inserts.partition_point(|i| i.0 < b);
            let mut ins = from + self.inserts[from..].partition_point(|i| i.0 == b);
            let s = self.rev_spans[b as usize];
            // The compare that set the flags, if they still hold its result.
            let mut last: Option<(u32, u32, u32)> = None;
            let mut at = s.end;
            loop {
                while ins > from && self.inserts[ins - 1].1 == at {
                    ins -= 1;
                    let v = self.inserts[ins].2;
                    self.code.push(Mi { k: K::Const, d: v, a: NONE, b: NONE, c: NONE, ..Mi::default() });
                }
                if at == s.start { break; }
                at -= 1;
                let m = self.rev[at as usize];
                if m.fl & COMPARES != 0 {
                    if last == Some((m.enc, m.a, m.b)) { continue; }
                    // A final equality branch only needs Z. A plain register
                    // comparison in the opposite order already set it.
                    if at == s.start + 1 && m.enc & !sf(true) == SUBS | 31 && last == Some((m.enc, m.b, m.a)) {
                        let next = self.rev[s.start as usize];
                        if next.k == K::Branch && (next.enc == b_cond(EQ) || next.enc == b_cond(NE)) { continue }
                    }
                    last = Some((m.enc, m.a, m.b));
                } else if m.fl & SETS_FLAGS != 0 || matches!(m.k, K::Call | K::Print) {
                    last = None;
                }
                self.code.push(m);
            }
            self.spans[b as usize] = Span { start, end: self.code.len() as u32 };
        }
    }

    // ------------------------------------------------------------ Operands

    fn new_vreg(&mut self) -> u32 {
        self.vregs.push(Vreg { con: Con::Num(0), is_const: false, float: false, wide: false });
        self.vregs.len() as u32 - 1
    }
    fn new_float_vreg(&mut self) -> u32 {
        self.vregs.push(Vreg { con: Con::Num(0), is_const: false, float: true, wide: false });
        self.vregs.len() as u32 - 1
    }
    fn vreg(&mut self, f: &Func, v: Value) -> u32 {
        if self.vreg_of[v.0 as usize] == NONE {
            let r = self.new_vreg();
            let ty = f.ty(v);
            self.vregs[r as usize].float = ty.is_float();
            if ty.size() == 16 { self.vregs[r as usize].wide = true; self.vectors = true; }
            self.vreg_of[v.0 as usize] = r;
        }
        self.vreg_of[v.0 as usize]
    }
    /// The register of `v`, extended as its type demands.
    fn whole(&mut self, f: &Func, v: Value) -> u32 {
        self.clean[v.0 as usize] = true;
        self.vreg(f, v)
    }

    /// The value whose low 32 bits equal those of `v`.
    #[inline]
    fn strip_w(&self, f: &Func, v: Value) -> Value { if let Op::Cast(_) = f.node(v).op { self.strip_casts_w(f, v) } else { v } }
    /// The value whose register serves for `v` in full.
    #[inline]
    fn strip(&self, f: &Func, v: Value) -> Value { if let Op::Cast(_) = f.node(v).op { self.strip_casts(f, v) } else { v } }
    fn strip_casts_w(&self, f: &Func, mut v: Value) -> Value {
        while let Op::Cast(a) = f.node(v).op && same_low_half(f.ty(a), f.ty(v)) { v = a; }
        v
    }
    fn strip_casts(&self, f: &Func, mut v: Value) -> Value {
        if matches!(f.ty(v), Ty::I8 | Ty::I16 | Ty::I32) { return self.strip_w(f, v); }
        while let Op::Cast(a) = f.node(v).op {
            let same = match (f.ty(a), f.ty(v)) {
                (from, to) if from.is_float() || to.is_float() => from == to,
                (from, to) if to.bits() < 32 => same_low_half(from, to),
                (Ty::Bool | Ty::U8 | Ty::U16 | Ty::U32, _) => true,
                (_, to) if to.bits() == 64 && let Some(l) = wide_source(f, v) => return l,
                (Ty::I8 | Ty::I16, _) => false,
                (Ty::I32, Ty::U32) => match f.node(a).op {
                    // 32-bit instructions clear the upper half.
                    Op::Bin { op: BinOp::Mul, trap, .. } => !trap,
                    Op::Bin { op, .. } => op != BinOp::Shr,
                    Op::Not(_) | Op::Neg { .. } | Op::DivUnchecked { .. } | Op::RemUnchecked { .. } | Op::Select { .. } => true,
                    Op::Load { .. } => !self.wide[a.0 as usize],
                    _ => false,
                },
                (from, Ty::U32) => match f.node(a).op {
                    Op::Bin { op: BinOp::Shr, b, .. } if !from.is_signed() => matches!(f.node(b).op, Op::Const(c) if (32..64).contains(&c)),
                    Op::Cast(c) if f.ty(c) == Ty::U32 => { v = c; continue }
                    _ => false,
                },
                (Ty::I32, _) => false,
                _ => true,
            };
            if !same { break; }
            v = a;
        }
        v
    }
    fn look(&self, f: &Func, x: bool, v: Value) -> Value { if x { self.strip(f, v) } else { self.strip_w(f, v) } }

    fn konst(&self, f: &Func, x: bool, v: Value) -> Option<u64> {
        let v = self.look(f, x, v);
        match f.node(v).op { Op::Const(c) => Some(canon(f.ty(v), c) & width_mask(x)), _ => None }
    }
    /// An F32/F64 that is zero of either sign.
    fn float_zero(&self, f: &Func, v: Value) -> bool {
        let s = self.strip(f, v);
        let ty = f.ty(s);
        matches!(f.node(s).op, Op::Const(c) if c & !(1u64 << (ty.bits() - 1)) == 0)
    }

    /// The register holding `v`, for an instruction of width `x`.
    fn reg(&mut self, f: &Func, x: bool, v: Value) -> u32 {
        let v = self.look(f, x, v);
        if let Some(c) = con(f, v) { return self.const_reg(f, v, c); }
        self.whole(f, v)
    }
    /// The same, or the zero register.
    fn regz(&mut self, f: &Func, x: bool, v: Value) -> u32 {
        if self.konst(f, x, v) == Some(0) { ZERO } else { self.reg(f, x, v) }
    }
    /// A register whose low `bits` bits are those of `v`, an integer or Bool.
    fn low(&mut self, f: &Func, mut v: Value, bits: u32) -> u32 {
        // A smaller type has to be extended first.
        while f.ty(v).bits() >= bits {
            v = match f.node(v).op {
                Op::Cast(a) if !f.ty(a).is_float() && f.ty(a).bits() >= bits => a,
                Op::Bin { op: BinOp::And, a, b, .. } if self.once(v) && self.konst(f, false, b).is_some_and(|c| low_ones(c).is_some_and(|n| n >= bits)) => a,
                _ => break,
            }
        }
        if f.ty(v).bits() < bits || con(f, v).is_some() || matches!(f.node(v).op, Op::Cast(_)) { self.reg(f, false, v) } else { self.vreg(f, v) }
    }
    /// The same, or the zero register.
    fn lowz(&mut self, f: &Func, v: Value, bits: u32) -> u32 {
        if self.konst(f, false, v) == Some(0) { ZERO } else { self.low(f, v, bits) }
    }

    fn const_reg(&mut self, f: &Func, v: Value, c: Con) -> u32 {
        if let Con::Slot(..) = c { return self.extra_const(c, false); }
        let mut i = self.const_of[v.0 as usize];
        if i == NONE {
            let r = self.vreg(f, v);
            i = self.new_const(r, c);
            self.const_of[v.0 as usize] = i;
        }
        self.use_const(i)
    }
    /// A constant that no node stands for.
    fn extra_const(&mut self, c: Con, float: bool) -> u32 {
        if let Con::Slot(s, _) = c { self.slot_used[s as usize] = true; }
        let known = self.extra.iter().rev().take(LOOK_BACK).find(|e| (e.0, e.1) == (c, float)).map(|e| e.2);
        let i = known.unwrap_or_else(|| {
            let r = self.new_vreg();
            self.vregs[r as usize].float = float;
            let i = self.new_const(r, c);
            self.extra.push((c, float, i));
            i
        });
        self.use_const(i)
    }
    fn new_const(&mut self, r: u32, c: Con) -> u32 {
        (self.vregs[r as usize].con, self.vregs[r as usize].is_const) = (c, true);
        self.consts.push(ConstUse { v: r, block: self.cur, at_block: self.cur, at: 0 });
        self.consts.len() as u32 - 1
    }
    fn use_const(&mut self, i: u32) -> u32 {
        let c = &mut self.consts[i as usize];
        c.at_block = self.cur;
        self.touched.push(i);
        c.v
    }

    /// An operand that may be a constant.
    fn arg(&mut self, f: &Func, v: Value) -> Arg {
        let v = self.strip(f, v);
        let float = f.ty(v).is_float();
        match con(f, v) {
            Some(c) => { if let Con::Slot(s, _) = c { self.slot_used[s as usize] = true; } Arg { v: NONE, float, c } }
            None => Arg { v: self.whole(f, v), float, c: Con::Num(0) },
        }
    }

    // ------------------------------------------------------------ Emission

    fn push(&mut self, k: K, enc: u32, a: u32, d: u32, n: u32) {
        self.t.push(Mi { k, fl: 0, enc, d, a, b: NONE, c: NONE, n });
    }
    fn op_fl(&mut self, fl: u8, mut enc: u32, d: u32, mut a: u32, mut b: u32, mut c: u32) {
        if a == ZERO { a = NONE; enc |= 31 << 5; }
        if b == ZERO { b = NONE; enc |= 31 << 16; }
        if c == ZERO { c = NONE; enc |= 31 << 10; }
        self.t.push(Mi { k: K::Op, fl, enc, d, a, b, c, n: 0 });
    }
    fn op(&mut self, enc: u32, d: u32, a: u32, b: u32) { self.op_fl(0, enc, d, a, b, NONE); }
    fn op3(&mut self, enc: u32, d: u32, a: u32, b: u32, c: u32) { self.op_fl(0, enc, d, a, b, c); }
    /// Sets flags only.
    fn compare(&mut self, enc: u32, a: u32, b: u32) { self.op_fl(SETS_FLAGS | COMPARES, enc | 31, NONE, a, b, NONE); }
    fn csel(&mut self, op: u32, x: bool, cc: u32, d: u32, a: u32, b: u32) { self.op_fl(READS_FLAGS, cs(op, x, cc), d, a, b, NONE); }
    fn trap_if(&mut self, enc: u32, a: u32, kind: u32, loc: Loc) {
        let t = Trap { kind, loc, args: NO_ARGS };
        // Checks of one node come together and often share their location.
        let n = if self.traps.last() == Some(&t) { self.traps.len() - 1 } else { self.traps.push(t); self.traps.len() - 1 };
        self.push(K::Trap, enc, a, NONE, n as u32);
    }
}

const NO_ARGS: [Arg; 2] = [Arg { v: NONE, float: false, c: Con::Num(0) }; 2];

/// The number that all lanes of the vector `v` are.
fn equal_lanes(f: &Func, v: Value) -> Option<Value> {
    let Op::Join { a, b } = f.node(v).op else { return None };
    if a != b { None } else if f.ty(a).is_vector() { equal_lanes(f, a) } else { Some(a) }
}
/// The vector whose two numbers these are.
fn halves(f: &Func, a: Value, b: Value) -> Option<Value> {
    match (f.node(a).op, f.node(b).op) { (Op::Half { a: v, high: p }, Op::Half { a: w, high: q }) if v == w && p != q => Some(v), _ => None }
}
/// The constant that `v` is, as its register holds it.
fn con(f: &Func, v: Value) -> Option<Con> {
    match f.node(v).op {
        Op::Const(c) => Some(Con::Num(canon(f.ty(v), c))),
        Op::SlotAddr(s) => Some(Con::Slot(s.0, 0)),
        Op::StrAddr(s) => Some(Con::Str(s)),
        Op::TableAddr(n) => Some(Con::Table(n)),
        Op::FnAddr(s) => Some(Con::Func(s.0)),
        _ => None,
    }
}
/// Do the registers of a value and of the value cast agree in the low 32 bits?
fn same_low_half(from: Ty, to: Ty) -> bool {
    if from.is_float() || to.is_float() { return from == to; }
    // The value has to survive a cast to a smaller type.
    to.bits() >= 32 || from == to || from.bits() < to.bits() && (!from.is_signed() || to.is_signed())
}
/// The load that gives `v`, a cast to 64 bits, if it extends the sign itself.
fn wide_source(f: &Func, v: Value) -> Option<Value> {
    let Op::Cast(mut a) = f.node(v).op else { return None };
    if f.ty(v).bits() != 64 || f.ty(v).is_float() { return None; }
    loop {
        let ty = f.ty(a);
        if !ty.is_signed() || ty.bits() == 64 { return None; }
        match f.node(a).op {
            Op::Load { .. } => return Some(a),
            Op::Cast(c) if f.ty(c).is_signed() && f.ty(c).bits() <= ty.bits() => a = c,
            _ => return None,
        }
    }
}

/// What a selected operand looks like in the second position of an instruction.
#[derive(Clone, Copy)]
enum Second { Reg(u32), Shifted(u32, u32, u32), Sxtw(u32, u32) }

impl Isel {
    fn once(&self, v: Value) -> bool { self.uses[v.0 as usize] == 1 && self.near(v) }
    /// May `v` be computed at its use instead? Never moves work into a loop.
    fn near(&self, v: Value) -> bool { self.depth_of(v) >= self.depth }
    fn depth_of(&self, v: Value) -> u32 { self.block_depth[self.def_block[v.0 as usize] as usize] }

    /// `v` as a constant shift: (source, kind, amount), with 0 < amount < width.
    fn shift(&self, f: &Func, x: bool, v: Value) -> Option<(Value, u32, u32)> {
        let v = self.look(f, x, v);
        let bits = if x { 64 } else { 32 };
        if f.ty(v).bits() != bits { return None; }
        let Op::Bin { op: op @ (BinOp::Shl | BinOp::Shr), a, b, trap, .. } = f.node(v).op else { return None };
        let c = self.konst(f, true, b)?;
        if trap && c >= bits as u64 { return None; }
        let c = c as u32 & (bits - 1);
        if c == 0 { return None; }
        Some((a, if op == BinOp::Shl { LSL } else if f.ty(v).is_signed() { ASR } else { LSR }, c))
    }
    fn shift_once(&self, f: &Func, x: bool, v: Value) -> Option<(Value, u32, u32)> {
        if !self.once(self.look(f, x, v)) { return None; }
        self.shift(f, x, v)
    }
    /// `v` as a sign-extended i32 or smaller, for 64-bit users.
    fn sxtw(&self, f: &Func, v: Value) -> Option<Value> {
        let v = self.strip(f, v);
        match f.node(v).op {
            Op::Cast(a) if f.ty(a).is_signed() && f.ty(a).bits() < 64 && f.ty(v).bits() == 64 && !f.ty(v).is_float() && self.once(v) => Some(a),
            _ => None,
        }
    }

    /// Would `second` fold something?
    fn folds(&self, f: &Func, x: bool, v: Value, extend: bool) -> bool {
        self.shift_once(f, x, v).is_some() || extend && x && self.sxtw(f, v).is_some()
    }
    fn second(&mut self, f: &Func, x: bool, v: Value, extend: bool) -> Second {
        if let Some((a, kind, by)) = self.shift_once(f, x, v) {
            if extend && x && kind == LSL && by <= 4 && let Some(w) = self.sxtw(f, a) {
                return Second::Sxtw(self.reg(f, false, w), by);
            }
            return Second::Shifted(self.reg(f, x, a), kind, by);
        }
        if extend && x && let Some(w) = self.sxtw(f, v) { return Second::Sxtw(self.reg(f, false, w), 0); }
        Second::Reg(self.regz(f, x, v))
    }

    /// d = a op b for ADD, ADDS, SUB or SUBS; `d` is NONE to set flags only.
    fn add_sub(&mut self, f: &Func, op: u32, x: bool, d: u32, a: Value, b: Value) {
        let fl = if op & 0x2000_0000 == 0 { 0 } else if d == NONE { SETS_FLAGS | COMPARES } else { SETS_FLAGS };
        let rd = if d == NONE { 31 } else { 0 };
        if let Some((imm, neg)) = self.konst(f, x, b).and_then(|c| add_imm_of(c, x)) {
            let n = self.reg(f, x, a);
            self.op_fl(fl, arith_i(if neg { flip(op) } else { op }, x, imm) | rd, d, n, NONE, NONE);
            return;
        }
        match self.second(f, x, b, true) {
            Second::Reg(m) => { let n = self.regz(f, x, a); self.op_fl(fl, sh(op, x, LSL, 0) | rd, d, n, m, NONE) }
            Second::Shifted(m, kind, by) => { let n = self.regz(f, x, a); self.op_fl(fl, sh(op, x, kind, by) | rd, d, n, m, NONE) }
            Second::Sxtw(m, by) => { let n = self.reg(f, x, a); self.op_fl(fl, ext_sxtw(op, by) | rd, d, n, m, NONE) }
        }
    }
    /// The same for operations where the operands can be exchanged.
    fn add_either(&mut self, f: &Func, op: u32, x: bool, d: u32, mut a: Value, mut b: Value) {
        if self.konst(f, x, a).is_some() || self.konst(f, x, b).is_none() && !self.folds(f, x, b, true) && self.folds(f, x, a, true) {
            (a, b) = (b, a);
        }
        self.add_sub(f, op, x, d, a, b);
    }

    // ------------------------------------------------------------ Conditions

    /// Sets the flags for a comparison and returns the condition code.
    fn cmp_flags(&mut self, f: &Func, mut op: CmpOp, mut a: Value, mut b: Value) -> u32 {
        let ty = f.ty(a);
        if ty.is_float() {
            let single = ty == Ty::F32;
            if self.float_zero(f, a) && !self.float_zero(f, b) { (a, b, op) = (b, a, swap(op)); }
            let n = self.reg(f, true, a);
            let (enc, m) = if self.float_zero(f, b) { (fp_s(FCMP_ZERO, single), NONE) } else { (fp_s(FCMP, single), self.reg(f, true, b)) };
            self.op_fl(SETS_FLAGS | COMPARES, enc, NONE, n, m, NONE);
            return float_code(op);
        }
        let (x, signed) = (ty.bits() == 64, ty.is_signed());
        if self.konst(f, x, a).is_some() || self.konst(f, x, b).is_none() && !self.folds(f, x, b, true) && self.folds(f, x, a, true) {
            (a, b) = (b, a);
            op = swap(op);
        }
        if let Some(c) = self.konst(f, x, b) {
            if c == 0 && matches!(op, CmpOp::Eq | CmpOp::Ne) && let Some(cc) = self.zero_flags(f, x, op, a) { return cc; }
            if add_imm_of(c, x).is_none() {
                // x < c is x <= c - 1, and so on.
                let max = width_mask(x) >> signed as u32;
                let min = if signed { max + 1 } else { 0 };
                let other = match op {
                    CmpOp::Lt if c != min => Some((CmpOp::Le, c.wrapping_sub(1))),
                    CmpOp::Ge if c != min => Some((CmpOp::Gt, c.wrapping_sub(1))),
                    CmpOp::Gt if c != max => Some((CmpOp::Ge, c.wrapping_add(1))),
                    CmpOp::Le if c != max => Some((CmpOp::Lt, c.wrapping_add(1))),
                    _ => None,
                };
                if let Some((op, c)) = other && let Some((imm, neg)) = add_imm_of(c & width_mask(x), x) {
                    let n = self.reg(f, x, a);
                    self.compare(arith_i(if neg { ADDS } else { SUBS }, x, imm), n, NONE);
                    return cond_code(op, signed);
                }
            }
        }
        self.add_sub(f, SUBS, x, NONE, a, b);
        cond_code(op, signed)
    }

    /// Flags for `a == 0` or `a != 0` where `a` is itself worth folding.
    fn zero_flags(&mut self, f: &Func, x: bool, op: CmpOp, a: Value) -> Option<u32> {
        let v = self.look(f, x, a);
        if !self.once(v) || (f.ty(v).bits() == 64) != x { return None; }
        match f.node(v).op {
            Op::Bin { op: BinOp::And, a, b, .. } => {
                if let Some(field) = self.konst(f, x, b).and_then(|c| bitmask(c, x)) {
                    let n = self.reg(f, x, a);
                    self.compare(ands_i(x, field), n, NONE);
                } else {
                    let (n, m) = (self.regz(f, x, a), self.regz(f, x, b));
                    self.compare(sh(ANDS, x, LSL, 0), n, m);
                }
            }
            Op::Bin { op: BinOp::Sub, a, b, trap: false, .. } => return Some(self.cmp_flags(f, op, a, b)),
            _ => return None,
        }
        Some(cond_code(op, false))
    }

    /// Evaluates a Bool, negated if `neg`. With `flags`, only as flags.
    fn cond(&mut self, f: &Func, v: Value, mut neg: bool, flags: bool, level: u32) -> Cond {
        let mut v = self.strip(f, v);
        while let Op::Not(a) = f.node(v).op { v = self.strip(f, a); neg = !neg; }
        let c = self.cond_of(f, v, neg, flags, level).unwrap_or_else(|| {
            let r = self.reg(f, false, v);
            Cond::Zero(r, false, neg)
        });
        if !flags { return c; }
        match c {
            Cond::Flags(_) => c,
            Cond::Zero(r, x, z) => { self.compare(arith_i(SUBS, x, 0), r, NONE); Cond::Flags(if z { EQ } else { NE }) }
            Cond::Bit(r, bit, set) => {
                self.compare(ands_i(true, bitmask(1 << bit, true).unwrap()), r, NONE);
                Cond::Flags(if set { NE } else { EQ })
            }
        }
    }
    fn flags(&mut self, f: &Func, v: Value, neg: bool, level: u32) -> u32 {
        match self.cond(f, v, neg, true, level) { Cond::Flags(cc) => cc, _ => unreachable!() }
    }

    fn cond_of(&mut self, f: &Func, v: Value, neg: bool, flags: bool, level: u32) -> Option<Cond> {
        if !self.near(v) { return None; }
        if let Op::Cmp { op, a, b } = f.node(v).op {
            let ty = f.ty(a);
            if ty.is_float() { return Some(Cond::Flags(self.cmp_flags(f, op, a, b) ^ neg as u32)); }
            let x = ty.bits() == 64;
            let (op, a, b) = if self.konst(f, x, a).is_some() { (swap(op), b, a) } else { (op, a, b) };
            if !flags && self.konst(f, x, b) == Some(0) {
                match op {
                    CmpOp::Eq | CmpOp::Ne => {
                        let zero = (op == CmpOp::Eq) != neg;
                        if let Some((n, bit)) = self.one_bit(f, x, a) { return Some(Cond::Bit(n, bit, !zero)); }
                        let w = self.look(f, x, a);
                        let folds = self.once(w) && (f.ty(w).bits() == 64) == x
                            && matches!(f.node(w).op, Op::Bin { op: BinOp::And, .. } | Op::Bin { op: BinOp::Sub, trap: false, .. });
                        if !folds { return Some(Cond::Zero(self.reg(f, x, a), x, zero)); }
                    }
                    CmpOp::Lt | CmpOp::Ge if ty.is_signed() => {
                        return Some(Cond::Bit(self.reg(f, x, a), ty.bits() - 1, (op == CmpOp::Lt) != neg));
                    }
                    _ => {}
                }
            }
            return Some(Cond::Flags(self.cmp_flags(f, op, a, b) ^ neg as u32));
        }
        // (kind, first, second) of a conjunction or disjunction.
        let (and, p, q) = self.junction(f, v)?;
        if !self.once(v) || level > 6 { return None; }
        let (p, q) = if self.is_leaf(f, q) || !self.is_leaf(f, p) { (p, q) } else { (q, p) };
        // One compare needs a big immediate: do that one first.
        let (p, q) = if self.is_leaf(f, p) && !self.fits_ccmp(f, q) && self.fits_ccmp(f, p) { (q, p) } else { (p, q) };
        let cc1 = self.flags(f, p, false, level + 1);
        let cc = self.ccmp(f, q, if and { cc1 } else { cc1 ^ 1 }, !and);
        Some(Cond::Flags(cc ^ neg as u32))
    }

    fn junction(&self, f: &Func, v: Value) -> Option<(bool, Value, Value)> {
        match f.node(v).op {
            Op::Bin { op: BinOp::And, a, b, .. } => Some((true, a, b)),
            Op::Bin { op: BinOp::Or, a, b, .. } => Some((false, a, b)),
            Op::Select { cond, a, b } if self.konst(f, false, b) == Some(0) => Some((true, cond, a)),
            Op::Select { cond, a, b } if self.konst(f, false, a) == Some(1) => Some((false, cond, b)),
            _ => None,
        }
    }
    /// The comparison `v` stands for, and whether it is negated.
    fn compare_of(&self, f: &Func, v: Value) -> Option<(CmpOp, Value, Value, bool)> {
        let (mut v, mut neg) = (self.strip(f, v), false);
        while let Op::Not(a) = f.node(v).op { v = self.strip(f, a); neg = !neg; }
        match f.node(v).op { Op::Cmp { op, a, b } if self.near(v) => Some((op, a, b, neg)), _ => None }
    }
    fn is_leaf(&self, f: &Func, v: Value) -> bool {
        let mut v = self.strip(f, v);
        while let Op::Not(a) = f.node(v).op { v = self.strip(f, a); }
        !(self.near(v) && self.once(v) && self.junction(f, v).is_some())
    }
    fn fits_ccmp(&self, f: &Func, v: Value) -> bool {
        let Some((_, a, b, _)) = self.compare_of(f, v) else { return true };
        if f.ty(a).is_float() { return !self.float_zero(f, a) && !self.float_zero(f, b); }
        let x = f.ty(a).bits() == 64;
        match self.konst(f, x, b).or(self.konst(f, x, a)) { Some(c) => (-31..32).contains(&sext(x, c)), None => true }
    }
    /// Evaluates `v` if condition `cc` holds; otherwise the result is `other`.
    fn ccmp(&mut self, f: &Func, v: Value, cc: u32, other: bool) -> u32 {
        let Some((op, a, b, neg)) = self.compare_of(f, v) else {
            let r = self.reg(f, false, v);
            // Bool != 0.
            self.op_fl(SETS_FLAGS, ccmp_i(false, false, 0, nzcv_for(if other { NE } else { EQ }), cc), NONE, r, NONE, NONE);
            return NE;
        };
        let ty = f.ty(a);
        if ty.is_float() {
            let want = float_code(op) ^ neg as u32;
            let (n, m) = (self.reg(f, true, a), self.reg(f, true, b));
            self.op_fl(SETS_FLAGS, fp_s(fccmp(nzcv_for(if other { want } else { want ^ 1 }), cc), ty == Ty::F32), NONE, n, m, NONE);
            return want;
        }
        let x = ty.bits() == 64;
        let (op, a, b) = if self.konst(f, x, a).is_some() { (swap(op), b, a) } else { (op, a, b) };
        let want = cond_code(op, ty.is_signed()) ^ neg as u32;
        let nzcv = nzcv_for(if other { want } else { want ^ 1 });
        match self.konst(f, x, b).map(|c| sext(x, c)) {
            Some(c) if (-31..32).contains(&c) => {
                let n = self.reg(f, x, a);
                self.op_fl(SETS_FLAGS, ccmp_i(c < 0, x, c.unsigned_abs() as u32, nzcv, cc), NONE, n, NONE, NONE);
            }
            _ => {
                let (n, m) = (self.regz(f, x, a), self.regz(f, x, b));
                self.op_fl(SETS_FLAGS, ccmp_r(x, nzcv, cc), NONE, n, m, NONE);
            }
        }
        want
    }

    /// `v` as the test of a single bit.
    fn one_bit(&mut self, f: &Func, x: bool, v: Value) -> Option<(u32, u32)> {
        let v = self.look(f, x, v);
        if !self.near(v) { return None; }
        let Op::Bin { op: BinOp::And, a, b, .. } = f.node(v).op else { return None };
        let c = self.konst(f, x, b)?;
        if !c.is_power_of_two() { return None; }
        let mut bit = c.trailing_zeros();
        let x = f.ty(v).bits() == 64;
        let mut a = self.look(f, x, a);
        if let Some((s, kind, by)) = self.shift_once(f, x, a) && kind != LSL && bit + by < f.ty(v).bits() {
            a = s;
            bit += by;
        }
        Some((self.reg(f, x, a), bit))
    }

    // ------------------------------------------------------------ Nodes

    // Match the contiguous run of widening sums, or of counts of bytes, made by group. Only
    // address arithmetic and wrapping adds may separate the reads.
    fn sums(&self, f: &Func, index: usize, last: Value) -> Option<(Value, Value, u32)> {
        let nodes = &f.blocks[self.cur as usize].nodes;
        let Op::Packet { kind, lane, b: than, .. } = f.node(last).op else { return None };
        let n = match kind {
            pon_ssa::Packet::Sum if lane == Ty::U32 && f.ty(last).bits() == 64 => 8,
            pon_ssa::Packet::Count(_) if lane.size() == 1 => 4,
            _ => return None,
        };
        let packet = |v: Value| match f.node(v).op {
            Op::Packet { kind: k, lane: l, a, b } if (k, l, b) == (kind, lane, than) && self.once(v) => Some(a),
            _ => None,
        };
        let run = &nodes[index.checked_sub(3 * (n - 1))?..=index];
        let base = packet(run[0])?;
        for k in 1..n {
            let (prev, addr, part, sum) = (run[3 * k - 3], run[3 * k - 2], run[3 * k - 1], run[3 * k]);
            let Op::Bin { op: BinOp::Add, a, b, trap: false, .. } = f.node(sum).op else { return None };
            if a != prev || b != part || !self.once(prev) || packet(part)? != addr { return None }
            let Op::Bin { op: BinOp::Add, a, b, trap: false, .. } = f.node(addr).op else { return None };
            if a != base || f.node(b).op != Op::Const(16 * k as u64) { return None }
        }
        Some((base, run[0], n as u32))
    }

    fn node(&mut self, f: &Func, v: Value, index: usize) {
        let node = *f.node(v);
        let ty = node.ty;
        let x = ty.bits() == 64;
        match node.op {
            Op::Param | Op::Const(_) | Op::SlotAddr(_) | Op::StrAddr(_) | Op::TableAddr(_) | Op::FnAddr(_) => {}
            Op::Call { callee, args, caller } => {
                self.call(f, v, Target::Func(callee), f.args(args));
                if caller.pos != pon_ir::Pos::default() && caller.pos != pon_ir::Pos::LIBRARY {
                    self.calls.last_mut().unwrap().more = v.0 + 1;
                }
            }
            Op::Atomic { op, args, .. } => {
                // Reserve the call registers but emit inline. For an indirect
                // call more is zero, otherwise it identifies the atomic node.
                self.call_to(f, v, None, &f.args(args)[..op.inputs()]);
                self.calls.last_mut().unwrap().more = v.0 + 1;
            }
            Op::CallAt { args } => self.call_to(f, v, None, f.args(args)),
            Op::CallC { f: CFn::Landing, .. } => {}
            Op::CallC { f: c, args } => {
                let target = match c {
                    // Our allocator is for one thread only.
                    CFn::Malloc | CFn::Realloc | CFn::Free if pon_ir::threads() => Target::Import(Import::C(c)),
                    CFn::Attempt => Target::Runtime(Runtime::Attempt),
                    CFn::Exit if pon_ir::threads() => Target::Runtime(Runtime::End),
                    CFn::Block => Target::Runtime(Runtime::Block),
                    CFn::Malloc => Target::Runtime(Runtime::Malloc),
                    CFn::Realloc => Target::Runtime(Runtime::Realloc),
                    CFn::Free => Target::Runtime(Runtime::Free),
                    CFn::Abort => Target::Runtime(Runtime::Abort),
                    c => Target::Import(Import::C(c)),
                };
                self.call(f, v, target, f.args(args))
            }
            Op::Bin { op: BinOp::Rem, a, b, .. } if ty == Ty::F64 => self.call(f, v, Target::Import(Import::Fmod), &[a, b]),
            Op::Bin { op: BinOp::Rem, a, b, .. } if ty == Ty::F32 => {
                let (na, nb) = (self.reg(f, false, a), self.reg(f, false, b));
                let (da, db, dr) = (self.new_float_vreg(), self.new_float_vreg(), self.new_float_vreg());
                self.op(FCVT_DS, da, na, NONE);
                self.op(FCVT_DS, db, nb, NONE);
                let at = self.pool.len() as u32;
                self.pool.push(Arg { v: da, float: true, c: Con::Num(0) });
                self.pool.push(Arg { v: db, float: true, c: Con::Num(0) });
                self.calls.push(Call { target: Some(Target::Import(Import::Fmod)), at, len: 2, more: 0 });
                self.push(K::Call, 0, NONE, dr, self.calls.len() as u32 - 1);
                let d = self.vreg(f, v);
                self.op(FCVT_SD, d, dr, NONE);
            }
            Op::PrintVal(a) if f.ty(a).is_float() && con(f, self.strip(f, a)).is_none() => {
                let rt = if f.ty(a) == Ty::F32 { Runtime::PrintF32 } else { Runtime::PrintF64 };
                self.call(f, v, Target::Runtime(rt), &[a]);
            }
            Op::PrintStr(_) | Op::PrintVal(_) | Op::PrintFixed { .. } => self.print(f, v, index),
            Op::PrintBytes { addr, len } => self.call(f, v, Target::Runtime(Runtime::PrintBytes), &[addr, len]),
            Op::Format { a, debug, buf } => {
                let rt = if f.ty(a).is_float() { Runtime::FormatF64 } else { Runtime::FormatInt };
                self.call(f, v, Target::Runtime(rt), &[buf, a]);
                self.calls.last_mut().unwrap().more = pon_codegen::format_mode(f.ty(a), debug);
            }
            Op::FormatFixed { a, digits, buf } => {
                self.call(f, v, Target::Runtime(Runtime::FormatF64), &[buf, a]);
                self.calls.last_mut().unwrap().more = pon_codegen::FORMAT_FIXED + digits;
            }
            Op::PanicBytes { addr, len, loc } => {
                self.call(f, v, Target::Runtime(Runtime::PanicBytes), &[addr, len]);
                self.calls.last_mut().unwrap().more = self.traps.len() as u32;
                self.traps.push(Trap { kind: 0, loc, args: NO_ARGS });
            }
            Op::Load { addr, off } => {
                let op = match ty {
                    Ty::F64 | Ty::F32x2 => mem_op(3, true, 1),
                    Ty::F64x2 | Ty::F32x4 => LDR_Q,
                    Ty::F32 => mem_op(2, true, 1),
                    _ if self.wide[v.0 as usize] => mem_op(ty.size().ilog2(), false, 2),
                    Ty::I8 | Ty::I16 => mem_op(ty.size().ilog2(), false, 3),
                    _ => mem_op(ty.size().ilog2(), false, 1),
                };
                let d = self.vreg(f, v);
                self.access(f, op, addr, off, d, NONE);
            }
            Op::Store { addr, off, a } => {
                let ty = f.ty(a);
                let log = ty.size().ilog2();
                let (op, value) = if ty.size() == 16 {
                    (STR_Q, self.reg(f, true, a))
                } else if ty.is_float() {
                    let v = self.strip(f, a);
                    match f.node(v).op {
                        // Zero is there already, and other constants are cheaper to make in x registers.
                        Op::Const(0) => (mem_op(log, false, 0), ZERO),
                        Op::Const(c) if self.vreg_of[v.0 as usize] == NONE => (mem_op(log, false, 0), self.extra_const(Con::Num(c), false)),
                        _ => (mem_op(log, true, 0), self.reg(f, true, v)),
                    }
                } else if ty.bits() == 64 {
                    (mem_op(3, false, 0), self.regz(f, true, a))
                } else {
                    (mem_op(log, false, 0), self.lowz(f, a, ty.bits()))
                };
                self.access(f, op, addr, off, NONE, value);
            }
            Op::Vector { a, b, c, .. } => {
                self.expressions = true;
                let d = if ty == Ty::Unit { NONE } else { self.vreg(f, v) };
                let a = self.reg(f, true, a);
                let b = self.reg(f, f.ty(b).bits() == 64, b);
                let c = self.reg(f, f.ty(c).bits() == 64, c);
                self.t.push(Mi { k: K::Packet, a, b, c, d, n: v.0, ..Mi::default() });
            }
            Op::Packet { a, b, .. } => {
                let d = if ty == Ty::Unit { NONE } else { self.vreg(f, v) };
                let a = self.reg(f, true, a);
                let b = b.map_or(NONE, |x| self.reg(f, f.ty(x).bits() == 64, x));
                self.t.push(Mi { k: K::Packet, a, b, c: NONE, d, n: v.0, ..Mi::default() });
            }
            Op::Copy { size: 0, .. } => {}
            Op::Copy { to, from, size, .. } if size > MAX_INLINE_COPY => {
                let at = self.pool.len() as u32;
                for v in [to, from] { let a = self.arg(f, v); self.pool.push(a); }
                self.pool.push(Arg { v: NONE, float: false, c: Con::Num(size as u64) });
                self.calls.push(Call { target: Some(Target::Import(Import::C(CFn::Memcpy))), at, len: 3, more: 0 });
                self.push(K::Call, 0, NONE, NONE, self.calls.len() as u32 - 1);
            }
            Op::Copy { to, from, size, .. } => {
                let ((to, a), (from, b)) = (self.place(f, to), self.place(f, from));
                self.copies.push(Copy { to, from, size });
                self.push(K::Copy, 0, a, NONE, self.copies.len() as u32 - 1);
                self.t.last_mut().unwrap().b = b;
            }
            Op::Bounds { index, len, loc } => {
                let cc = self.cmp_flags(f, CmpOp::Lt, index, len);
                let args = [self.arg(f, index), self.arg(f, len)];
                self.traps.push(Trap { kind: T_BOUNDS, loc, args });
                self.push(K::Bounds, b_cond(cc ^ 1), args[0].v, NONE, self.traps.len() as u32 - 1);
                self.t.last_mut().unwrap().b = args[1].v;
            }
            _ => {
                let d = self.vreg(f, v);
                match node.op {
                    Op::Bin { op: BinOp::Mul, a, b, .. } if ty.is_vector() && (equal_lanes(f, a).is_some() || equal_lanes(f, b).is_some()) => {
                        let (all, one) = match equal_lanes(f, b) { Some(one) => (a, one), None => (b, equal_lanes(f, a).unwrap()) };
                        let (n, m) = (self.reg(f, x, all), self.reg(f, x, one));
                        self.op(vector(FMUL_BY_2D, ty), d, n, m);
                    }
                    Op::Bin { op, a, b, .. } if ty.is_vector() => {
                        let (n, m) = (self.reg(f, x, a), self.reg(f, x, b));
                        let enc = match op { BinOp::Add => FADD_2D, BinOp::Sub => FSUB_2D, BinOp::Mul => FMUL_2D, _ => FDIV_2D };
                        self.op(vector(enc, ty), d, n, m);
                    }
                    Op::Neg { a, .. } if ty.is_vector() => {
                        let n = self.reg(f, x, a);
                        self.op(vector(FNEG_2D, ty), d, n, NONE);
                    }
                    Op::Float { a, .. } if ty.is_vector() => {
                        let n = self.reg(f, x, a);
                        self.op(vector(FSQRT_2D, ty), d, n, NONE);
                    }
                    Op::Join { a, b } => {
                        let (n, m) = (self.reg(f, x, a), self.reg(f, x, b));
                        self.op(if ty == Ty::F32x2 { ZIP1_2S } else { ZIP1_2D }, d, n, m);
                    }
                    Op::Half { a, high } => {
                        let n = self.reg(f, x, a);
                        self.op(if !high { FMOV } else if ty == Ty::F32 { DUP_S1 } else { DUP_D1 }, d, n, NONE);
                    }
                    Op::Bin { op: BinOp::Add, a, b, .. } if ty.is_float() && self.once(a) && self.once(b) && halves(f, a, b).is_some() => {
                        let n = self.reg(f, x, halves(f, a, b).unwrap());
                        self.op(fp_s(FADDP_2D, ty == Ty::F32), d, n, NONE);
                    }
                    Op::Bin { op, a, b, .. } if ty.is_float() => {
                        let (n, m) = (self.reg(f, x, a), self.reg(f, x, b));
                        let enc = match op { BinOp::Add => FADD, BinOp::Sub => FSUB, BinOp::Mul => FMUL, _ => FDIV };
                        self.op(fp_s(enc, ty == Ty::F32), d, n, m);
                    }
                    Op::Neg { a, .. } if ty.is_float() => {
                        let s = ty == Ty::F32;
                        self.float_unary(f, fp_s(FNEG, s), BinOp::Mul, fp_s(FNMUL, s), d, a);
                    }
                    Op::Float { op, a } => {
                        let s = ty == Ty::F32;
                        match op {
                            FloatOp::Abs => self.float_unary(f, fp_s(FABS, s), BinOp::Sub, fp_s(FABD, s), d, a),
                            _ => {
                                let n = self.reg(f, x, a);
                                let enc = match op { FloatOp::Sqrt => FSQRT, FloatOp::Floor => FRINTM, FloatOp::Ceil => FRINTP, FloatOp::Trunc => FRINTZ, _ => FRINTA };
                                self.op(fp_s(enc, s), d, n, NONE);
                            }
                        }
                    }
                    Op::Fma { a, b, c } => {
                        let (n, m, acc) = (self.reg(f, x, a), self.reg(f, x, b), self.reg(f, x, c));
                        self.op3(fp_s(FMADD, ty == Ty::F32), d, n, m, acc);
                    }
                    Op::Bin { op: op @ (BinOp::Add | BinOp::Sub | BinOp::Mul | BinOp::And | BinOp::Or | BinOp::Xor | BinOp::Shl | BinOp::Shr), a, b, trap, loc } if small(ty) =>
                        self.small_bin(f, op, ty, self.clean[v.0 as usize], d, a, b, trap.then_some(loc)),
                    Op::Not(a) if small(ty) => {
                        let clean = self.clean[v.0 as usize];
                        let n = if clean { self.reg(f, false, a) } else { self.low(f, a, ty.bits()) };
                        let ones = if ty.is_signed() { !0 } else { canon(ty, (1 << ty.bits()) - 1) };
                        if ones == !0 { self.op(ORN_, d, ZERO, n) } else { self.op(logic_imm(EOR, false, 0, 0, bitmask(ones, false).unwrap()), d, n, NONE) }
                    }
                    Op::Neg { a, trap, loc } if small(ty) => {
                        let n = if trap { self.reg(f, false, a) } else { self.low(f, a, ty.bits()) };
                        let t = if !trap && self.clean[v.0 as usize] { self.new_vreg() } else { d };
                        self.op(SUB, t, ZERO, n);
                        if trap { self.check_small(ty, t, T_NEG, loc); }
                        if t != d { self.extend(ty, d, t); }
                    }
                    Op::Bin { op: BinOp::Add, b, .. } if matches!(f.node(b).op, Op::Packet { .. })
                        && let Some((base, first, enc)) = self.sums(f, index, b) => {
                        let a = self.reg(f, true, base);
                        let b = match f.node(first).op {
                            Op::Packet { kind: pon_ssa::Packet::Count(_), b: Some(b), .. } => { self.expressions = true; self.reg(f, false, b) }
                            _ => NONE,
                        };
                        self.t.push(Mi { k: K::Packet, enc, a, b, c: NONE, d, n: first.0, ..Mi::default() });
                    }
                    Op::Bin { op, a, b, trap, loc } => self.bin(f, op, ty, d, a, b, trap, loc),
                    Op::DivUnchecked { a, b } => self.div_rem(f, true, ty, d, a, b, None),
                    Op::RemUnchecked { a, b } => self.div_rem(f, false, ty, d, a, b, None),
                    Op::Cmp { .. } => self.bool_value(f, d, v),
                    Op::Not(a) if ty == Ty::Bool => {
                        let s = self.strip(f, a);
                        if matches!(f.node(s).op, Op::Cmp { .. }) && self.near(s) { self.bool_value(f, d, v) }
                        else { let n = self.reg(f, false, a); self.op(logic_imm(EOR, false, 0, 0, bitmask(1, false).unwrap()), d, n, NONE); }
                    }
                    Op::Not(a) => self.logic(f, ORN_, x, d, None, a),
                    Op::Neg { a, trap, loc } => {
                        if !trap && self.mul_add(f, MSUB, x, d, None, a) { return; }
                        let s = self.second(f, x, a, false);
                        let (m, kind, by) = match s { Second::Shifted(m, k, b) => (m, k, b), Second::Reg(m) => (m, 0, 0), _ => unreachable!() };
                        self.op_fl(if trap { SETS_FLAGS } else { 0 }, sh(if trap { SUBS } else { SUB }, x, kind, by), d, ZERO, m, NONE);
                        if trap { self.trap_if(b_cond(VS), NONE, T_NEG, loc); }
                    }
                    Op::Cast(a) => self.cast(f, ty, d, a),
                    Op::Bits(a) => {
                        let n = self.reg(f, x, a);
                        self.op(match (ty.is_float(), ty.size() == 8) { (true, true) => FMOV_DX, (true, false) => FMOV_SW, (false, true) => FMOV_XD, (false, false) => FMOV_WS }, d, n, NONE);
                    }
                    Op::Select { cond, a, b } if ty.is_float() => {
                        let cc = self.flags(f, cond, false, 0);
                        let (n, m) = (self.reg(f, x, a), self.reg(f, x, b));
                        self.op_fl(READS_FLAGS, fp_s(fcsel(cc), ty == Ty::F32), d, n, m, NONE);
                    }
                    Op::Select { cond, a, b } => self.select(f, x, d, cond, a, b),
                    Op::MulHi { a, b } => self.mul_hi(f, ty, d, a, b, 0),
                    Op::Bit { op, a } => self.bit_op(f, v, op, ty, d, a),
                    Op::Rotate { left, a, b } => self.rotate_op(f, v, left, ty, d, a, b),
                    _ => unreachable!(),
                }
            }
        }
    }

    fn call(&mut self, f: &Func, v: Value, target: Target, args: &[Value]) { self.call_to(f, v, Some(target), args) }
    fn call_to(&mut self, f: &Func, v: Value, target: Option<Target>, args: &[Value]) {
        let at = self.pool.len() as u32;
        // `arg` may not push to the pool, so the range stays whole.
        for &a in args { let a = self.arg(f, a); self.pool.push(a); }
        self.calls.push(Call { target, at, len: args.len() as u32, more: 0 });
        let d = self.vreg_of[v.0 as usize];
        self.push(K::Call, 0, NONE, d, self.calls.len() as u32 - 1);
    }

    /// d = `alone`(a), or `both`(p, q) if `a` is `inner`(p, q). Those that
    /// have both in one instruction still round only once.
    fn float_unary(&mut self, f: &Func, alone: u32, inner: BinOp, both: u32, d: u32, a: Value) {
        let s = self.strip(f, a);
        if self.once(s) && let Op::Bin { op, a: p, b: q, .. } = f.node(s).op && op == inner {
            let (n, m) = (self.reg(f, true, p), self.reg(f, true, q));
            self.op(both, d, n, m);
            return;
        }
        let n = self.reg(f, true, s);
        self.op(alone, d, n, NONE);
    }

    fn float_to_int(&mut self, f: &Func, single: bool, ty: Ty, d: u32, a: Value) {
        let mut s = self.strip(f, a);
        let mut mode = TO_Z;
        if self.once(s) && let Op::Float { op, a } = f.node(s).op {
            mode = match op { FloatOp::Floor => TO_M, FloatOp::Ceil => TO_P, FloatOp::Trunc => TO_Z, FloatOp::Round => TO_A, _ => NONE };
            if mode == NONE { mode = TO_Z } else { s = a }
        }
        let n = self.reg(f, true, s);
        let signed = ty.is_signed();
        if !small(ty) { self.op(fp_s(fcvt(mode, signed, ty.bits() == 64), single), d, n, NONE); return; }
        // The instruction saturates at the limits of 32 bits, so go on from there.
        let top = (1u64 << (ty.bits() - signed as u32)) - 1;
        let t = self.new_vreg();
        self.op(fp_s(fcvt(mode, signed, false), single), t, n, NONE);
        let max = self.extra_const(Con::Num(top), false);
        let first = if signed { self.new_vreg() } else { d };
        match arith_imm(top) {
            Some(i) => self.compare(arith_i(SUBS, false, i), t, NONE),
            None => self.compare(sh(SUBS, false, LSL, 0), t, max),
        }
        self.csel(CSEL, false, if signed { LT } else { LO }, first, t, max);
        if signed {
            let min = self.extra_const(Con::Num(canon(ty, top + 1)), false);
            self.compare(arith_i(ADDS, false, arith_imm(top + 1).unwrap()), first, NONE);
            self.csel(CSEL, false, GT, d, first, min);
        }
    }

    /// Only reached for casts that change the register.
    fn cast(&mut self, f: &Func, ty: Ty, d: u32, a: Value) {
        let from = f.ty(a);
        if from.is_float() && ty.is_float() {
            let n = self.reg(f, true, a);
            self.op(if ty == Ty::F64 { FCVT_DS } else { FCVT_SD }, d, n, NONE);
            return;
        }
        if from.is_float() { return self.float_to_int(f, from == Ty::F32, ty, d, a); }
        if ty.is_float() {
            let (x, a) = match self.sxtw(f, a) { Some(w) if from.is_signed() => (false, w), _ => (from.bits() == 64, a) };
            let n = self.reg(f, x, a);
            self.op(fp_s(icvtf(from.is_signed(), x), ty == Ty::F32), d, n, NONE);
        } else if small(ty) {
            let n = self.low(f, a, ty.bits());
            self.extend(ty, d, n);
        } else if small(from) {
            // Extends the sign to 32 bits, for u32, or 64.
            let n = self.low(f, a, from.bits());
            self.op(bfx(true, ty.bits() == 64, 0, from.bits()), d, n, NONE);
        } else if ty.bits() == 64 && from == Ty::I32 {
            if let Some((s, kind, by)) = self.shift_once(f, false, a) {
                let enc = if kind == LSL { bfiz(true, true, by, 32 - by) } else { bfx(kind == ASR, true, by, 32 - by) };
                let n = self.reg(f, false, s);
                self.op(enc, d, n, NONE);
                return;
            }
            let n = self.reg(f, false, a);
            self.op(SXTW, d, n, NONE);
        } else {
            let n = self.reg(f, false, a);
            self.op(ORR | 31 << 5, d, NONE, n);
        }
    }

    /// Materializes a Cmp or its negation as 0 or 1.
    fn bool_value(&mut self, f: &Func, d: u32, v: Value) {
        // The sign bit needs no flags.
        if let Some((op @ (CmpOp::Lt | CmpOp::Ge), a, b, neg)) = self.compare_of(f, v)
            && f.ty(a).is_signed() && (op == CmpOp::Lt) != neg
        {
            let x = f.ty(a).bits() == 64;
            if self.konst(f, x, b) == Some(0) {
                let n = self.reg(f, x, a);
                self.op(bfx(false, x, f.ty(a).bits() - 1, 1), d, n, NONE);
                return;
            }
        }
        let cc = self.flags(f, v, false, 0);
        self.csel(CSINC, false, cc ^ 1, d, ZERO, ZERO);
    }

    fn select(&mut self, f: &Func, x: bool, d: u32, cond: Value, a: Value, b: Value) {
        let mask = width_mask(x);
        let (ka, kb) = (self.konst(f, x, a), self.konst(f, x, b));
        // Evaluated last, but its code goes first.
        let cc = self.flags(f, cond, false, 0);
        if let (Some(p), Some(q)) = (ka, kb) {
            let inc = |p: u64| p.wrapping_add(1) & mask;
            let pairs = [
                (q == inc(p), CSINC, cc, a), (p == inc(q), CSINC, cc ^ 1, b),
                (q == !p & mask, CSINV, cc, a), (q == p.wrapping_neg() & mask, CSNEG, cc, a),
            ];
            // With 0 and 1 or -1 the zero register serves for both sides.
            for (fits, op, cc, base) in pairs {
                if !fits { continue; }
                let (op, cc, base) = if op == CSINV && p != 0 && q == 0 { (op, cc ^ 1, b) } else { (op, cc, base) };
                let r = self.regz(f, x, base);
                self.csel(op, x, cc, d, r, r);
                return;
            }
        }
        for (cc, a, b, kb) in [(cc, a, b, kb), (cc ^ 1, b, a, ka)] {
            // d = cc ? a : b, where b is a variation of something else.
            if kb == Some(1) || kb == Some(mask) {
                let n = self.regz(f, x, a);
                self.csel(if kb == Some(1) { CSINC } else { CSINV }, x, cc, d, n, ZERO);
                return;
            }
            let s = self.look(f, x, b);
            if !self.once(s) || f.ty(s).bits() != width(x) { continue; }
            let (op, m) = match f.node(s).op {
                Op::Bin { op: BinOp::Add, a: m, b: one, trap: false, .. } if self.konst(f, x, one) == Some(1) => (CSINC, m),
                Op::Not(m) if f.ty(s) != Ty::Bool => (CSINV, m),
                Op::Neg { a: m, trap: false, .. } => (CSNEG, m),
                _ => continue,
            };
            let (n, m) = (self.regz(f, x, a), self.regz(f, x, m));
            self.csel(op, x, cc, d, n, m);
            return;
        }
        let (n, m) = (self.regz(f, x, a), self.regz(f, x, b));
        self.csel(CSEL, x, cc, d, n, m);
    }

    #[allow(clippy::too_many_arguments)]
    fn bin(&mut self, f: &Func, op: BinOp, ty: Ty, d: u32, a: Value, b: Value, trap: bool, loc: Loc) {
        let (x, signed) = (ty.bits() == 64, ty.is_signed());
        match op {
            BinOp::Add if trap => {
                self.add_either(f, ADDS, x, d, a, b);
                self.trap_if(b_cond(if signed { VS } else { HS }), NONE, T_ADD, loc);
            }
            BinOp::Sub if trap => {
                self.add_sub(f, SUBS, x, d, a, b);
                self.trap_if(b_cond(if signed { VS } else { LO }), NONE, T_SUB, loc);
            }
            BinOp::Add => {
                let konst = self.konst(f, x, a).or(self.konst(f, x, b)).and_then(|c| add_imm_of(c, x)).is_some();
                if !konst {
                    if self.mul_add(f, MADD, x, d, Some(a), b) || self.mul_add(f, MADD, x, d, Some(b), a) { return; }
                    if x && (self.add_carry(f, d, a, b) || self.add_carry(f, d, b, a)) { return; }
                    if self.add_bool(f, x, d, a, b) || self.add_bool(f, x, d, b, a) { return; }
                    if self.rotate(f, x, d, a, b) { return; }
                }
                self.add_either(f, ADD, x, d, a, b);
            }
            BinOp::Sub => {
                if self.mul_add(f, MSUB, x, d, Some(a), b) { return; }
                if x && self.sub_borrow(f, d, a, b) { return; }
                self.add_sub(f, SUB, x, d, a, b);
            }
            BinOp::Mul => self.mul(f, ty, d, a, b, trap, loc),
            BinOp::Div => self.div_rem(f, true, ty, d, a, b, Some(loc)),
            BinOp::Rem => self.div_rem(f, false, ty, d, a, b, Some(loc)),
            BinOp::And | BinOp::Or if ty == Ty::Bool => {
                let and = op == BinOp::And;
                let (a, b) = if self.compare_of(f, a).is_some() { (a, b) } else { (b, a) };
                if self.compare_of(f, a).is_none() { self.logic(f, if and { AND } else { ORR }, false, d, Some(a), b); return; }
                let cc = self.flags(f, a, false, 0);
                if self.compare_of(f, b).is_some() {
                    let cc = self.ccmp(f, b, if and { cc } else { cc ^ 1 }, !and);
                    self.csel(CSINC, false, cc ^ 1, d, ZERO, ZERO);
                } else {
                    // a ? b : 0, or !a ? b : 1.
                    let n = self.regz(f, false, b);
                    if and { self.csel(CSEL, false, cc, d, n, ZERO) } else { self.csel(CSINC, false, cc ^ 1, d, n, ZERO) }
                }
            }
            BinOp::And => {
                for (a, b) in [(a, b), (b, a)] {
                    if let Some(m) = self.konst(f, x, b) && self.mask(f, x, d, a, m) { return; }
                }
                self.logic(f, AND, x, d, Some(a), b);
            }
            BinOp::Or => if !self.rotate(f, x, d, a, b) { self.logic(f, ORR, x, d, Some(a), b) },
            BinOp::Xor => if !self.rotate(f, x, d, a, b) { self.logic(f, EOR, x, d, Some(a), b) },
            BinOp::Shl | BinOp::Shr => self.shift_value(f, op == BinOp::Shl, ty, d, a, b, trap, loc),
        }
    }

    /// d = a op b, where for ORN `a` may be missing.
    fn logic(&mut self, f: &Func, op: u32, x: bool, d: u32, a: Option<Value>, mut b: Value) {
        let mut op = op;
        let mut a = a;
        if let Some(p) = a {
            let not = |s: &Isel, v: Value| {
                let v = s.look(f, x, v);
                match f.node(v).op {
                    Op::Not(w) if f.ty(v).bits() == width(x) && s.once(v) => Some(w),
                    _ => None,
                }
            };
            let turns = |s: &Isel, v: Value| s.folds(f, x, v, false) || s.rotated_once(f, x, v).is_some();
            if self.konst(f, x, p).is_some() || self.konst(f, x, b).is_none() && not(self, b).is_none()
                && (not(self, p).is_some() || !turns(self, b) && turns(self, p))
            {
                (a, b) = (Some(b), p);
            }
            if let Some(c) = self.konst(f, x, b) {
                if let Some(field) = bitmask(c, x) {
                    let n = self.reg(f, x, a.unwrap());
                    self.op(logic_imm(op, x, 0, 0, field), d, n, NONE);
                    return;
                }
            } else if let Some(w) = not(self, b) {
                op |= 0x0020_0000;
                b = w;
            }
        }
        let (m, kind, by) = if let Some((v, by)) = self.rotated_once(f, x, b) { (self.reg(f, x, v), ROR, by) } else {
            match self.second(f, x, b, false) { Second::Shifted(m, k, b) => (m, k, b), Second::Reg(m) => (m, 0, 0), _ => unreachable!() }
        };
        let n = match a { Some(a) => self.regz(f, x, a), None => ZERO };
        self.op(sh(op, x, kind, by), d, n, m);
    }

    /// d = a & m, if a bitfield extraction or plain move does it.
    fn mask(&mut self, f: &Func, x: bool, d: u32, a: Value, m: u64) -> bool {
        let bits = if x { 64 } else { 32 };
        if let Some((s, kind, by)) = self.shift_once(f, x, a) {
            if kind != LSL && let Some(w) = low_ones(m) && (kind == LSR || w + by <= bits) {
                let n = self.reg(f, x, s);
                self.op(bfx(false, x, by, w.min(bits - by)), d, n, NONE);
                return true;
            }
            if kind == LSL && let Some(w) = low_ones(m >> by) && by + w <= bits {
                let n = self.reg(f, x, s);
                self.op(bfiz(false, x, by, w), d, n, NONE);
                return true;
            }
        }
        false
    }

    /// (p << k) | (q >> (bits - k)), also with + or ^: p, q and bits - k.
    fn halves(&self, f: &Func, x: bool, a: Value, b: Value) -> Option<(Value, Value, u32)> {
        let (p, q) = (self.shift_once(f, x, a)?, self.shift_once(f, x, b)?);
        let (p, q) = if p.1 == LSL { (p, q) } else { (q, p) };
        (p.1 == LSL && q.1 == LSR && p.2 + q.2 == if x { 64 } else { 32 }).then_some((p.0, q.0, q.2))
    }
    fn rotate(&mut self, f: &Func, x: bool, d: u32, a: Value, b: Value) -> bool {
        let Some((p, q, by)) = self.halves(f, x, a, b) else { return false };
        let (n, m) = (self.reg(f, x, p), self.reg(f, x, q));
        self.op(extr(x, by), d, n, m);
        true
    }
    /// `v` as a value rotated right, for logical instructions.
    fn rotated_once(&self, f: &Func, x: bool, v: Value) -> Option<(Value, u32)> {
        let v = self.look(f, x, v);
        if !self.once(v) || f.ty(v).bits() != width(x) { return None; }
        let Op::Bin { op: BinOp::Or | BinOp::Xor | BinOp::Add, a, b, trap: false, .. } = f.node(v).op else { return None };
        let (p, q, by) = self.halves(f, x, a, b)?;
        (self.look(f, x, p) == self.look(f, x, q)).then_some((p, by))
    }

    /// d = a + (b as integer), where b is a comparison.
    fn add_bool(&mut self, f: &Func, x: bool, d: u32, a: Value, b: Value) -> bool {
        let mut s = b;
        while let Op::Cast(c) = f.node(s).op { if !self.once(s) { return false; } s = c; }
        if f.ty(s) != Ty::Bool || self.compare_of(f, s).is_none() || !self.once(s) { return false; }
        let cc = self.flags(f, s, false, 0);
        let n = self.regz(f, x, a);
        self.csel(CSINC, x, cc ^ 1, d, n, n);
        true
    }

    /// `(a_hi + b_hi) + ((a_lo + b_lo) < a_lo) as u64` -> `adds xzr, a_lo, b_lo; adc d, a_hi, b_hi`.
    fn add_carry(&mut self, f: &Func, d: u32, sum: Value, carry: Value) -> bool {
        let sum = self.look(f, true, sum);
        if !self.once(sum) { return false; }
        let Op::Bin { op: BinOp::Add, a: a_hi, b: b_hi, trap: false, .. } = f.node(sum).op else { return false };
        let mut c = carry;
        while let Op::Cast(inner) = f.node(c).op { if !self.once(c) { return false; } c = inner; }
        if !self.once(c) { return false; }
        let Op::Cmp { op: CmpOp::Lt, a: lo, b: side } = f.node(c).op else { return false };
        if f.ty(lo) != Ty::U64 { return false; }
        let Op::Bin { op: BinOp::Add, a: a_lo, b: b_lo, trap: false, .. } = f.node(lo).op else { return false };
        if side != a_lo && side != b_lo { return false; }
        let (nh, mh) = (self.regz(f, true, a_hi), self.regz(f, true, b_hi));
        self.add_either(f, ADDS, true, NONE, a_lo, b_lo);
        self.op_fl(READS_FLAGS, ADC_X, d, nh, mh, NONE);
        true
    }

    /// `(a_hi - b_hi) - (a_lo < b_lo) as u64` -> `subs xzr, a_lo, b_lo; sbc d, a_hi, b_hi`.
    fn sub_borrow(&mut self, f: &Func, d: u32, diff: Value, borrow: Value) -> bool {
        let diff = self.look(f, true, diff);
        if !self.once(diff) { return false; }
        let Op::Bin { op: BinOp::Sub, a: a_hi, b: b_hi, trap: false, .. } = f.node(diff).op else { return false };
        let mut c = borrow;
        while let Op::Cast(inner) = f.node(c).op { if !self.once(c) { return false; } c = inner; }
        if !self.once(c) { return false; }
        let Op::Cmp { op: CmpOp::Lt, a: a_lo, b: b_lo } = f.node(c).op else { return false };
        if f.ty(a_lo) != Ty::U64 { return false; }
        let (nh, mh) = (self.regz(f, true, a_hi), self.regz(f, true, b_hi));
        self.add_sub(f, SUBS, true, NONE, a_lo, b_lo);
        self.op_fl(READS_FLAGS, SBC_X, d, nh, mh, NONE);
        true
    }

    #[allow(clippy::too_many_arguments)]
    fn shift_value(&mut self, f: &Func, left: bool, ty: Ty, d: u32, a: Value, b: Value, trap: bool, loc: Loc) {
        let (x, signed, bits) = (ty.bits() == 64, ty.is_signed(), ty.bits());
        let kind = if left { LSL } else if signed { ASR } else { LSR };
        if let Some(c) = self.konst(f, true, b) && !(trap && c >= bits as u64) {
            let by = c as u32 & (bits - 1);
            if by == 0 {
                let m = self.regz(f, x, a);
                self.op(sh(ORR, x, LSL, 0), d, ZERO, m);
                return;
            }
            let s = self.look(f, x, a);
            if self.once(s) && let Op::MulHi { a: p, b: q } = f.node(s).op && !left && f.ty(s) == ty {
                self.mul_hi(f, ty, d, p, q, by);
                return;
            }
            let enc = if !left && let Some((s, LSL, first)) = self.shift_once(f, x, a) {
                // (s << first) >> by keeps one run of bits.
                let n = self.reg(f, x, s);
                Some((n, if by >= first { bfx(signed, x, by - first, bits - by) } else { bfiz(signed, x, first - by, bits - first) }))
            } else if left && let Op::Bin { op: BinOp::And, a: s, b: m, .. } = f.node(s).op && self.once(self.look(f, x, a)) && (f.ty(self.look(f, x, a)).bits() == 64) == x
                && let Some(w) = self.konst(f, x, m).and_then(low_ones)
            {
                let n = self.reg(f, x, s);
                Some((n, bfiz(false, x, by, w.min(bits - by))))
            } else if x && let Some(w) = self.sxtw(f, a) {
                let n = self.reg(f, false, w);
                if left { Some((n, bfiz(true, true, by, 32.min(64 - by)))) }
                else if kind == ASR && by < 32 { Some((n, bfx(true, true, by, 32 - by))) }
                else { return self.shift_plain(f, kind, x, d, a, by) }
            } else {
                None
            };
            match enc { Some((n, enc)) => self.op(enc, d, n, NONE), None => self.shift_plain(f, kind, x, d, a, by) }
            return;
        }
        if trap { self.check_amount(f, bits, b, left, loc); }
        // The hardware uses the amount modulo the width.
        let mut s = self.strip_w(f, b);
        if let Op::Bin { op: BinOp::And, a, b: m, .. } = f.node(s).op
            && self.konst(f, false, m).is_some_and(|m| m & (bits as u64 - 1) == bits as u64 - 1) && !trap { s = a; }
        let neg = match f.node(self.strip_w(f, s)).op {
            Op::Bin { op: BinOp::Sub, a, b, trap: false, .. } if !trap && self.konst(f, false, a).is_some_and(|c| c % bits as u64 == 0) && self.once(self.strip_w(f, s)) => Some(b),
            _ => None,
        };
        let m = if let Some(v) = neg {
            let (t, m) = (self.new_vreg(), self.reg(f, false, v));
            self.op(SUB, t, ZERO, m);
            t
        } else {
            self.reg(f, false, s)
        };
        let n = self.regz(f, x, a);
        self.op(shift_reg(kind, x, 0, 0, 0), d, n, m);
    }
    fn check_amount(&mut self, f: &Func, bits: u32, b: Value, left: bool, loc: Loc) {
        // The amount came from a 32-bit integer, whose sign extension
        // is out of range exactly when it is itself, as unsigned.
        let wide = f.ty(self.strip_w(f, b)).bits() == 64;
        let m = self.reg(f, wide, b);
        self.compare(arith_i(SUBS, wide, bits), m, NONE);
        self.trap_if(b_cond(HS), NONE, if left { T_SHL } else { T_SHR }, loc);
    }
    fn shift_plain(&mut self, f: &Func, kind: u32, x: bool, d: u32, a: Value, by: u32) {
        let n = self.reg(f, x, a);
        self.op(shift_imm(kind, x, 0, 0, by), d, n, NONE);
    }

    // ------------------------------------------------------------ 8 and 16 bits

    /// d = the low bits of `n`, extended as `ty` demands.
    fn extend(&mut self, ty: Ty, d: u32, n: u32) { self.op(bfx(ty.is_signed(), false, 0, ty.bits()), d, n, NONE); }
    /// Panics if `n`, the exact result, does not fit.
    fn check_small(&mut self, ty: Ty, n: u32, kind: u32, loc: Loc) {
        if ty.is_signed() {
            self.compare(SUBS | 0x0020_0000 | (if ty.bits() == 8 { 4 } else { 5 }) << 13, n, n);
        } else {
            self.compare(ands_i(false, bitmask(!((1 << ty.bits()) - 1) & 0xFFFF_FFFF, false).unwrap()), n, NONE);
        }
        self.trap_if(b_cond(NE), NONE, kind, loc);
    }

    /// All but divisions, done in 32 bits. The upper bits of the result matter
    /// only if `clean`. `trap` is the place of the overflow check.
    #[allow(clippy::too_many_arguments)]
    fn small_bin(&mut self, f: &Func, op: BinOp, ty: Ty, clean: bool, d: u32, a: Value, b: Value, trap: Option<Loc>) {
        let (bits, signed) = (ty.bits(), ty.is_signed());
        match op {
            BinOp::And | BinOp::Or | BinOp::Xor => {
                let (a, b) = if self.konst(f, false, a).is_some() { (b, a) } else { (a, b) };
                let word = match op { BinOp::And => AND, BinOp::Or => ORR, _ => EOR };
                let n = if clean { self.reg(f, false, a) } else { self.low(f, a, bits) };
                if let Some(field) = self.konst(f, false, b).and_then(|c| bitmask(c, false)) { self.op(logic_imm(word, false, 0, 0, field), d, n, NONE); return; }
                let m = if clean { self.regz(f, false, b) } else { self.lowz(f, b, bits) };
                self.op(word, d, n, m);
            }
            BinOp::Add | BinOp::Sub if let Some(loc) = trap => {
                let kind = if op == BinOp::Add { T_ADD } else { T_SUB };
                if op == BinOp::Sub && !signed {
                    self.add_sub(f, SUBS, false, d, a, b);
                    self.trap_if(b_cond(LO), NONE, kind, loc);
                    return;
                }
                if op == BinOp::Add { self.add_either(f, ADD, false, d, a, b) } else { self.add_sub(f, SUB, false, d, a, b) }
                self.check_small(ty, d, kind, loc);
            }
            BinOp::Mul if let Some(loc) = trap => {
                let (n, m) = (self.regz(f, false, a), self.regz(f, false, b));
                self.op3(MADD, d, n, m, ZERO);
                self.check_small(ty, d, T_MUL, loc);
            }
            BinOp::Add | BinOp::Sub | BinOp::Mul => {
                let t = if clean { self.new_vreg() } else { d };
                let (a, b) = if op != BinOp::Sub && self.konst(f, false, a).is_some() { (b, a) } else { (a, b) };
                if op != BinOp::Mul && let Some((imm, neg)) = self.konst(f, false, b).and_then(|c| add_imm_of(c, false)) {
                    let n = self.low(f, a, bits);
                    self.op(arith_i(if neg != (op == BinOp::Sub) { SUB } else { ADD }, false, imm), t, n, NONE);
                } else {
                    let (n, m) = (self.lowz(f, a, bits), self.lowz(f, b, bits));
                    match op { BinOp::Add => self.op(ADD, t, n, m), BinOp::Sub => self.op(SUB, t, n, m), _ => self.op3(MADD, t, n, m, ZERO) }
                }
                if clean { self.extend(ty, d, t); }
            }
            BinOp::Shl | BinOp::Shr => {
                let left = op == BinOp::Shl;
                if let Some(c) = self.konst(f, true, b) && !(trap.is_some() && c >= bits as u64) {
                    let by = c as u32 & (bits - 1);
                    let n = self.low(f, a, bits);
                    self.op(if left { bfiz(signed, false, by, bits - by) } else { bfx(signed, false, by, bits - by) }, d, n, NONE);
                    return;
                }
                let m = if let Some(loc) = trap {
                    self.check_amount(f, bits, b, left, loc);
                    self.reg(f, false, b)
                } else {
                    let (t, m) = (self.new_vreg(), self.reg(f, false, b));
                    self.op(logic_imm(AND, false, 0, 0, bitmask(bits as u64 - 1, false).unwrap()), t, m, NONE);
                    t
                };
                if !left {
                    let n = self.regz(f, false, a);
                    self.op(shift_reg(if signed { ASR } else { LSR }, false, 0, 0, 0), d, n, m);
                    return;
                }
                let t = if clean { self.new_vreg() } else { d };
                let n = self.lowz(f, a, bits);
                self.op(shift_reg(LSL, false, 0, 0, 0), t, n, m);
                if clean { self.extend(ty, d, t); }
            }
            BinOp::Div | BinOp::Rem => unreachable!(),
        }
    }

    // ------------------------------------------------------------ Memory

    /// The address `v` + `off` as a register or slot and an offset.
    fn split_address(&self, f: &Func, v: Value, off: i32) -> (Value, i64) {
        let (mut v, mut off) = (self.strip(f, v), off as i64);
        let first = (v, off);
        loop {
            // Someone needs this sum in a register anyway.
            if self.vreg_of[v.0 as usize] != NONE { break; }
            let Op::Bin { op: op @ (BinOp::Add | BinOp::Sub), a, b, trap: false, .. } = f.node(v).op else { break };
            let (a, c) = match (self.konst(f, true, a), self.konst(f, true, b)) {
                (_, Some(c)) => (a, if op == BinOp::Add { c as i64 } else { (c as i64).wrapping_neg() }),
                (Some(c), _) if op == BinOp::Add => (b, c as i64),
                _ => break,
            };
            let sum = off.wrapping_add(c);
            if sum as i32 as i64 != sum { break; }
            (v, off) = (self.strip(f, a), sum);
        }
        // Not worth it if the offset fits no instruction.
        if matches!(f.node(v).op, Op::SlotAddr(_)) || (-256..4096).contains(&off) { (v, off) } else { first }
    }

    /// Emits the load into `d`, or the store of `value`, that `op` stands for.
    fn access(&mut self, f: &Func, op: u32, addr: Value, off: i32, d: u32, value: u32) {
        let fl = if d == NONE { STORES } else { 0 };
        let (v, off) = self.split_address(f, addr, off);
        if let Op::SlotAddr(s) = f.node(v).op {
            self.slot_used[s.0 as usize] = true;
            self.places.push(Place { slot: s.0, off });
            self.push(K::Slot, op, NONE, d, self.places.len() as u32 - 1);
            let m = self.t.last_mut().unwrap();
            (m.fl, m.c) = (fl, if value == ZERO { NONE } else { value });
            return;
        }
        let (enc, n, m) = self.address(f, op, v, off);
        // The zero register goes into other bits than `op_fl` thinks.
        let (enc, value) = if value == ZERO { (enc | 31, NONE) } else { (enc, value) };
        self.op_fl(fl, enc, d, n, m, value);
    }

    /// The instruction with its addressing mode, base and index.
    fn address(&mut self, f: &Func, op: u32, v: Value, off: i64) -> (u32, u32, u32) {
        // A sum that others need in a register is best used from there.
        if self.vreg_of[v.0 as usize] == NONE && self.near(v) && let Op::Bin { op: BinOp::Add, a, b, trap: false, .. } = f.node(v).op {
            let ((p, i), (q, j)) = (self.split_address(f, a, 0), self.split_address(f, b, 0));
            let slot = |v: Value| matches!(f.node(v).op, Op::SlotAddr(_));
            let scaled = |s: &Isel, v: Value| s.near(s.strip(f, v)) && s.shift(f, true, v).is_some_and(|(_, kind, by)| kind == LSL && by == mem_log(op));
            let found = if slot(p) { Some((p, i, b)) } else if slot(q) { Some((q, j, a)) }
                else if off != 0 { None }
                else if !scaled(self, b) && (scaled(self, a) || self.sxtw(f, a).is_some()) { Some((b, 0, a)) } else { Some((a, 0, b)) };
            if let Some((base, more, index)) = found {
                let n = match f.node(base).op {
                    // The sum of address and offset is a constant.
                    Op::SlotAddr(s) if (more + off) as i32 as i64 == more + off => Some(self.extra_const(Con::Slot(s.0, (more + off) as i32), false)),
                    Op::SlotAddr(_) => None,
                    _ => Some(self.reg(f, true, base)),
                };
                if let Some(n) = n {
                    let shifted = if scaled(self, index) { self.shift(f, true, index) } else { None };
                    let (m, extend) = self.index(f, shifted.map_or(index, |s| s.0));
                    return (mem_index(op, extend, shifted.is_some()), n, m);
                }
            }
        }
        let n = self.reg(f, true, v);
        if let Some(enc) = mem_at(op, off) { return (enc, n, NONE); }
        if let Some((imm, neg)) = add_imm_of(off as u64, true) {
            let t = self.new_vreg();
            self.op(arith_i(if neg { SUB } else { ADD }, true, imm), t, n, NONE);
            return (mem_at(op, 0).unwrap(), t, NONE);
        }
        let m = self.extra_const(Con::Num(off as u64), false);
        (mem_index(op, UXTX, false), n, m)
    }

    /// An index and how the instruction has to extend it.
    fn index(&mut self, f: &Func, v: Value) -> (u32, u32) {
        let v = self.strip(f, v);
        if self.vreg_of[v.0 as usize] == NONE && self.near(v) && let Op::Cast(a) = f.node(v).op {
            if f.ty(v) == Ty::U32 && !f.ty(a).is_float() { return (self.reg(f, false, v), UXTW); }
            if f.ty(a).is_signed() && f.ty(a).bits() < 64 && f.ty(v).bits() == 64 { return (self.reg(f, false, a), SXTW_INDEX); }
        }
        (self.reg(f, true, v), UXTX)
    }

    /// One side of a Copy, and its register.
    fn place(&mut self, f: &Func, v: Value) -> (Place, u32) {
        let (v, off) = self.split_address(f, v, 0);
        if let Op::SlotAddr(s) = f.node(v).op {
            self.slot_used[s.0 as usize] = true;
            return (Place { slot: s.0, off }, NONE);
        }
        (Place { slot: NONE, off }, self.reg(f, true, v))
    }

    // ------------------------------------------------------------ Multiplication and division

    /// d = c + m or c - m where `m` is a product; `c` is None for 0.
    fn mul_add(&mut self, f: &Func, op: u32, x: bool, d: u32, c: Option<Value>, m: Value) -> bool {
        let m = self.look(f, x, m);
        if !self.once(m) || f.ty(m).bits() != width(x) { return false; }
        let Op::Bin { op: BinOp::Mul, a, b, trap: false, .. } = f.node(m).op else { return false };
        // One instruction and an addition are better than a multiplication.
        if [a, b].iter().any(|&v| self.konst(f, x, v).is_some_and(|c| c.is_power_of_two() || c > 1 && (c - 1).is_power_of_two())) { return false; }
        if x && let (Some(p), Some(q)) = (self.sxtw(f, a), self.sxtw(f, b)) {
            let (p, q) = (self.reg(f, false, p), self.reg(f, false, q));
            let c = match c { Some(c) => self.regz(f, x, c), None => ZERO };
            self.op3(if op == MADD { SMADDL } else { SMSUBL }, d, p, q, c);
            return true;
        }
        let (p, q) = (self.regz(f, x, a), self.regz(f, x, b));
        let c = match c { Some(c) => self.regz(f, x, c), None => ZERO };
        self.op3(op | sf(x), d, p, q, c);
        true
    }

    #[allow(clippy::too_many_arguments)]
    fn mul(&mut self, f: &Func, ty: Ty, d: u32, a: Value, b: Value, trap: bool, loc: Loc) {
        let (x, signed, bits) = (ty.bits() == 64, ty.is_signed(), ty.bits());
        let (a, b) = if self.konst(f, x, a).is_some() { (b, a) } else { (a, b) };
        let c = self.konst(f, x, b);
        if !trap {
            if let Some(c) = c && cheap_factor(c, x) {
                let n = self.reg(f, x, a);
                let k = c.trailing_zeros();
                let odd = c >> k;
                if odd == 1 {
                    if k == 0 { self.op(sh(ORR, x, LSL, 0), d, ZERO, n) } else { self.op(shift_imm(LSL, x, 0, 0, k), d, n, NONE) }
                    return;
                }
                // 2^i + 1, or 2^i - 1, times 2^k.
                let (up, i) = if (odd - 1).is_power_of_two() { (true, (odd - 1).trailing_zeros()) } else { (false, (odd + 1).trailing_zeros()) };
                if up {
                    let t = if k == 0 { d } else { self.new_vreg() };
                    self.op(sh(ADD, x, LSL, i), t, n, n);
                    if k != 0 { self.op(shift_imm(LSL, x, 0, 0, k), d, t, NONE); }
                } else {
                    let t = self.new_vreg();
                    self.op(shift_imm(LSL, x, 0, 0, i + k), t, n, NONE);
                    self.op(sh(SUB, x, LSL, k), d, t, n);
                }
                return;
            }
            if x && let (Some(p), Some(q)) = (self.sxtw(f, a), self.sxtw(f, b)) {
                let (p, q) = (self.reg(f, false, p), self.reg(f, false, q));
                self.op3(SMADDL, d, p, q, ZERO);
                return;
            }
            let (n, m) = (self.regz(f, x, a), self.regz(f, x, b));
            self.op3(MADD | sf(x), d, n, m, ZERO);
            return;
        }
        if let Some(c) = c && c.is_power_of_two() && c != 1 && !(signed && c >> (bits - 1) != 0) {
            let n = self.reg(f, x, a);
            let k = c.trailing_zeros();
            if k == 1 {
                self.op_fl(SETS_FLAGS, sh(ADDS, x, LSL, 0), d, n, n, NONE);
                self.trap_if(b_cond(if signed { VS } else { HS }), NONE, T_MUL, loc);
            } else {
                self.op(shift_imm(LSL, x, 0, 0, k), d, n, NONE);
                self.compare(sh(SUBS, x, if signed { ASR } else { LSR }, k), n, d);
                self.trap_if(b_cond(NE), NONE, T_MUL, loc);
            }
            return;
        }
        let (n, m) = (self.regz(f, x, a), self.regz(f, x, b));
        match (x, signed) {
            (false, true) => {
                self.op3(SMADDL, d, n, m, ZERO);
                self.compare(ext_sxtw(SUBS, 0), d, d);
                self.trap_if(b_cond(NE), NONE, T_MUL, loc);
            }
            (false, false) => {
                self.op3(UMADDL, d, n, m, ZERO);
                self.compare(ands_i(true, bitmask(0xFFFF_FFFF_0000_0000, true).unwrap()), d, NONE);
                self.trap_if(b_cond(NE), NONE, T_MUL, loc);
            }
            (true, _) => {
                let hi = self.new_vreg();
                self.op(if signed { SMULH } else { UMULH }, hi, n, m);
                self.op3(MADD | sf(true), d, n, m, ZERO);
                if signed {
                    self.compare(sh(SUBS, true, ASR, 63), hi, d);
                    self.trap_if(b_cond(NE), NONE, T_MUL, loc);
                } else {
                    self.trap_if(cbnz(true, 0), hi, T_MUL, loc);
                }
            }
        }
    }

    fn bit_op(&mut self, f: &Func, v: Value, op: BitOp, ty: Ty, d: u32, a: Value) {
        let src_ty = f.ty(a);
        let bits = src_ty.bits();
        let x = bits == 64;
        match op {
            BitOp::LeadingZeros => {
                if bits >= 32 {
                    let n = self.reg(f, x, a);
                    self.op(clz(x, 0, 0), d, n, NONE);
                } else {
                    let n = self.reg(f, false, a);
                    let t = self.new_vreg();
                    self.op(clz(false, 0, 0), t, n, NONE);
                    self.op(arith_i(SUB, false, 32 - bits), d, t, NONE);
                }
            }
            BitOp::TrailingZeros => {
                if bits >= 32 {
                    let n = self.reg(f, x, a);
                    let t = self.new_vreg();
                    self.op(rbit(x, 0, 0), t, n, NONE);
                    self.op(clz(x, 0, 0), d, t, NONE);
                } else {
                    let n = self.low(f, a, bits);
                    let t1 = self.new_vreg();
                    let t2 = self.new_vreg();
                    self.op(logic_imm(ORR, false, 0, 0, bitmask(1 << bits, false).unwrap()), t1, n, NONE);
                    self.op(rbit(false, 0, 0), t2, t1, NONE);
                    self.op(clz(false, 0, 0), d, t2, NONE);
                }
            }
            BitOp::CountOnes => {
                let n = self.reg(f, x, a);
                let f1 = self.new_float_vreg();
                let f2 = self.new_float_vreg();
                self.op(if x { FMOV_DX } else { FMOV_SW }, f1, n, NONE);
                self.op(CNT_8B, f2, f1, NONE);
                if bits == 8 {
                    self.op(FMOV_WS, d, f2, NONE);
                } else {
                    let f3 = self.new_float_vreg();
                    self.op(ADDV_8B, f3, f2, NONE);
                    self.op(FMOV_WS, d, f3, NONE);
                }
            }
            BitOp::SwapBytes => match bits {
                8 => {
                    let n = if self.clean[v.0 as usize] { self.reg(f, false, a) } else { self.low(f, a, 8) };
                    self.op(sh(ORR, false, LSL, 0), d, ZERO, n);
                }
                16 => {
                    let n = self.low(f, a, 16);
                    let t = if self.clean[v.0 as usize] { self.new_vreg() } else { d };
                    self.op(rev16(false, 0, 0), t, n, NONE);
                    if t != d { self.extend(ty, d, t); }
                }
                _ => {
                    let n = self.reg(f, x, a);
                    self.op(rev(x, 0, 0), d, n, NONE);
                }
            },
            BitOp::ReverseBits => {
                if bits >= 32 {
                    let n = self.reg(f, x, a);
                    self.op(rbit(x, 0, 0), d, n, NONE);
                } else {
                    let n = self.low(f, a, bits);
                    let t = self.new_vreg();
                    self.op(rbit(false, 0, 0), t, n, NONE);
                    self.op(shift_imm(LSR, false, 0, 0, 32 - bits), d, t, NONE);
                }
            }
        }
    }

    fn rotate_op(&mut self, f: &Func, v: Value, left: bool, ty: Ty, d: u32, a: Value, b: Value) {
        let bits = ty.bits();
        let x = bits == 64;
        let dup_small = |s: &mut Self, a: Value| {
            let n = s.reg(f, false, a);
            let dup = s.new_vreg();
            s.op(sh(ORR, false, LSL, bits), dup, n, n);
            dup
        };
        if let Some(c) = self.konst(f, false, b) {
            let k = (c as u32) & (bits - 1);
            let r = if left { (bits - k) & (bits - 1) } else { k };
            if r == 0 {
                let n = if small(ty) && !self.clean[v.0 as usize] { self.low(f, a, bits) } else { self.reg(f, x, a) };
                self.op(sh(ORR, x, LSL, 0), d, ZERO, n);
                return;
            }
            if bits >= 32 {
                let n = self.reg(f, x, a);
                self.op(extr(x, r), d, n, n);
            } else {
                let dup = dup_small(self, a);
                self.op(bfx(false, false, r, bits), d, dup, NONE);
            }
            return;
        }
        let mut m = self.reg(f, false, b);
        if left {
            let neg = self.new_vreg();
            self.op(SUB, neg, ZERO, m);
            m = neg;
        }
        if bits >= 32 {
            let n = self.reg(f, x, a);
            self.op(shift_reg(ROR, x, 0, 0, 0), d, n, m);
        } else {
            let dup = dup_small(self, a);
            let amt = self.new_vreg();
            self.op(logic_imm(AND, false, 0, 0, bitmask((bits - 1) as u64, false).unwrap()), amt, m, NONE);
            let t = if self.clean[v.0 as usize] { self.new_vreg() } else { d };
            self.op(shift_reg(LSR, false, 0, 0, 0), t, dup, amt);
            if t != d { self.extend(ty, d, t); }
        }
    }

    /// Upper half of a product, shifted right by `by`.
    fn mul_hi(&mut self, f: &Func, ty: Ty, d: u32, a: Value, b: Value, by: u32) {
        let (x, signed) = (ty.bits() == 64, ty.is_signed());
        let (n, m) = (self.regz(f, x, a), self.regz(f, x, b));
        let kind = if signed { ASR } else { LSR };
        if x {
            let t = if by == 0 { d } else { self.new_vreg() };
            self.op(if signed { SMULH } else { UMULH }, t, n, m);
            if by != 0 { self.op(shift_imm(kind, true, 0, 0, by), d, t, NONE); }
        } else {
            let t = self.new_vreg();
            self.op3(if signed { SMADDL } else { UMADDL }, t, n, m, ZERO);
            self.op(shift_imm(if by == 0 { LSR } else { kind }, true, 0, 0, 32 + by), d, t, NONE);
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn div_rem(&mut self, f: &Func, div: bool, ty: Ty, d: u32, a: Value, b: Value, check: Option<Loc>) {
        // Small integers are divided in 32 bits; only MIN / -1 does not fit.
        let (x, signed) = (ty.bits() == 64, ty.is_signed());
        let bits = width(x);
        let divisor = self.konst(f, x, b);
        if let Some(c) = divisor.filter(|&c| c.is_power_of_two() && c != 1 && !(signed && c >> (bits - 1) != 0)) {
            let n = self.reg(f, x, a);
            let k = c.trailing_zeros();
            let mask = bitmask(c - 1, x).unwrap();
            match (div, signed) {
                (true, false) => self.op(shift_imm(LSR, x, 0, 0, k), d, n, NONE),
                (false, false) => self.op(logic_imm(AND, x, 0, 0, mask), d, n, NONE),
                (true, true) => {
                    // Round towards zero: add 2^k - 1 to negative numbers.
                    let mut sign = n;
                    if k != 1 { sign = self.new_vreg(); self.op(shift_imm(ASR, x, 0, 0, bits - 1), sign, n, NONE); }
                    let t = self.new_vreg();
                    self.op(sh(ADD, x, LSR, bits - k), t, n, sign);
                    self.op(shift_imm(ASR, x, 0, 0, k), d, t, NONE);
                }
                (false, true) => {
                    let (p, q, t) = (self.new_vreg(), self.new_vreg(), self.new_vreg());
                    self.op(logic_imm(AND, x, 0, 0, mask), p, n, NONE);
                    self.op_fl(SETS_FLAGS, sh(SUBS, x, LSL, 0), t, ZERO, n, NONE);
                    self.op(logic_imm(AND, x, 0, 0, mask), q, t, NONE);
                    self.csel(CSNEG, x, MI, d, p, q);
                }
            }
            return;
        }
        let min = canon(ty, 1u64 << (ty.bits() - 1));
        let (n, m) = (self.regz(f, x, a), self.regz(f, x, b));
        if let Some(loc) = check {
            let (by_zero, overflow) = if div { (T_DIV_ZERO, T_DIV) } else { (T_REM_ZERO, T_REM) };
            if divisor.is_none_or(|c| c == 0) {
                let (enc, r) = if m == ZERO { (cbz(x, 31), NONE) } else { (cbz(x, 0), m) };
                self.trap_if(enc, r, by_zero, loc);
            }
            if signed && self.konst(f, x, a).is_none_or(|c| c == min) && divisor.is_none_or(|c| c == width_mask(x)) {
                // n - 1 overflows only for MIN.
                let one = arith_imm(1).unwrap();
                let n = self.reg(f, x, a);
                if small(ty) {
                    let min = arith_imm(1 << (ty.bits() - 1)).unwrap();
                    self.compare(arith_i(ADDS, x, min), n, NONE);
                    if divisor.is_none() { self.op_fl(SETS_FLAGS, ccmp_i(true, x, 1, 0, EQ), NONE, m, NONE, NONE); }
                    self.trap_if(b_cond(EQ), NONE, overflow, loc);
                } else if divisor.is_none() {
                    self.compare(arith_i(ADDS, x, one), m, NONE);
                    self.op_fl(SETS_FLAGS, ccmp_i(false, x, 1, 0, EQ), NONE, n, NONE, NONE);
                    self.trap_if(b_cond(VS), NONE, overflow, loc);
                } else {
                    self.compare(arith_i(SUBS, x, one), n, NONE);
                    self.trap_if(b_cond(VS), NONE, overflow, loc);
                }
            }
        }
        let divide = if signed { SDIV } else { UDIV } | sf(x);
        if div {
            self.op(divide, d, n, m);
        } else {
            let q = self.new_vreg();
            self.op(divide, q, n, m);
            self.op3(MSUB | sf(x), d, q, m, n);
        }
    }

    // ------------------------------------------------------------ Printing

    /// Turns a run of prints that ends with `last` into one printf.
    fn print(&mut self, f: &Func, last: Value, index: usize) {
        if self.printed[last.0 as usize] { return; }
        let nodes = &f.blocks[self.cur as usize].nodes;
        let mut first = index;
        let (mut count, mut floats) = (0, 0);
        for i in (0..=index).rev() {
            let v = nodes[i];
            match f.node(v).op {
                Op::PrintStr(_) => {}
                Op::PrintVal(a) | Op::PrintFixed { a, .. } => if self.known(f, a).is_none() {
                    // F32/F64 have a routine of their own, except with a fixed number
                    // of digits, but then NaN needs a second format.
                    if f.ty(a).is_float() {
                        if floats == 1 || matches!(f.node(v).op, Op::PrintVal(_)) { break; }
                        floats = 1;
                    }
                    if count == MAX_PRINT_ARGS { break; }
                    count += 1;
                },
                _ if pure(f, v) => continue,
                _ => break,
            }
            first = i;
        }
        let at = self.pool.len() as u32;
        let (mut fmt, mut nan, mut tys) = (vec![], vec![], vec![]);
        for &v in &nodes[first..=index] {
            let from = fmt.len();
            match f.node(v).op {
                Op::PrintStr(s) => pon_codegen::format_text(&mut fmt, &f.strs[s as usize]),
                Op::PrintVal(a) | Op::PrintFixed { a, .. } => {
                    let ty = f.ty(a);
                    match (self.known(f, a), f.node(v).op) {
                        (Some(c), Op::PrintFixed { digits, .. }) => write!(fmt, "{:.*}", digits as usize, f64::from_bits(c)).unwrap(),
                        (Some(c), _) => fmt.extend_from_slice(pon_ssa::mem::text(ty, c).as_bytes()),
                        (None, op) => {
                            let v = if ty.bits() == 64 { self.strip(f, a) } else { self.strip_w(f, a) };
                            // An address is a constant too.
                            let v = if con(f, v).is_some() { self.reg(f, true, v) } else { self.whole(f, v) };
                            self.pool.push(Arg { v, float: ty.is_float(), c: Con::Num(0) });
                            tys.push(ty);
                            match op {
                                Op::PrintFixed { digits, .. } => {
                                    // Skips the argument on Darwin (stack variadic); Linux passes float in d0.
                                    nan.extend_from_slice(if self.linux { b"NaN" } else { b"NaN%.0s" });
                                    write!(fmt, "%.{digits}f").unwrap();
                                    continue;
                                }
                                _ => fmt.extend_from_slice(match ty {
                                    Ty::Bool => b"%s", Ty::I8 | Ty::I16 | Ty::I32 => b"%d", Ty::U8 | Ty::U16 | Ty::U32 => b"%u", Ty::I64 => b"%lld", _ => b"%llu",
                                }),
                            }
                        }
                    }
                }
                _ => continue,
            }
            nan.extend_from_slice(&fmt[from..]);
        }
        for &v in &nodes[first..=index] { if !pure(f, v) { self.printed[v.0 as usize] = true; } }
        if fmt.is_empty() { return; }
        self.prints.push(Print { fmt, nan, at, tys });
        self.push(K::Print, 0, NONE, NONE, self.prints.len() as u32 - 1);
    }

    /// The bits of a printed value, if known.
    fn known(&self, f: &Func, a: Value) -> Option<u64> {
        let ty = f.ty(a);
        if ty.is_float() { return match f.node(self.strip(f, a)).op { Op::Const(c) => Some(c), _ => None }; }
        self.konst(f, ty.bits() == 64, a)
    }
}

/// Can a multiplication by `c` be done with at most two simple instructions?
fn cheap_factor(c: u64, x: bool) -> bool {
    if c == 0 { return false; }
    let odd = c >> c.trailing_zeros();
    odd == 1 || (odd - 1).is_power_of_two() && odd != 0 || odd != width_mask(x) && (odd + 1).is_power_of_two() && c.leading_zeros() > if x { 0 } else { 32 }
}
