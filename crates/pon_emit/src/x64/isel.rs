//! x86-64 instruction selection: SSA (`pon_ssa::Func`) to machine instructions
//! in the shared `Isel` buffers, ready for `ra::Ra::run_for::<X64Regs>`.
use crate::cfg::{Cfg, End};
use crate::isel::{
    Arg, CLOBBERS, Call, Con, Copy as MiCopy, FLOAT, Isel, K, Mi, Place, Print, STORES, Span,
    TIED, T_BOUNDS, Trap, Vreg,
};
use crate::x64::{INT_ARG_REGS, MemAt, PARAM_STACK, PacketAddr, XOp};
use crate::NONE;
use pon_codegen::{FORMAT_FIXED, format_const, format_mode, format_spec, format_text};
use pon_ir::*;
use pon_ssa::{Func, Loc, Op, Term, Value};
use std::io::Write;

const MAX_PRINT_ARGS: usize = 8;
const MAX_INLINE_COPY: u32 = 256;
/// A load goes into the instruction that uses it from this many nodes away at most: the registers
/// of the address live until there.
const MAX_FOLD: u32 = 8;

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

/// GPR clobber masks for fixed-register x86-64 instructions.
const CLOBBER_RAX: u32 = 1 << 0;
const CLOBBER_RCX: u32 = 1 << 1;
const CLOBBER_RAX_RDX: u32 = (1 << 0) | (1 << 2);

fn canon(ty: Ty, c: u64) -> u64 {
    match ty {
        Ty::I8 => c as i8 as i32 as u32 as u64,
        Ty::I16 => c as i16 as i32 as u32 as u64,
        _ => c,
    }
}

fn flip_cmp(op: CmpOp) -> CmpOp {
    match op {
        CmpOp::Eq => CmpOp::Eq,
        CmpOp::Ne => CmpOp::Ne,
        CmpOp::Lt => CmpOp::Gt,
        CmpOp::Le => CmpOp::Ge,
        CmpOp::Gt => CmpOp::Lt,
        CmpOp::Ge => CmpOp::Le,
    }
}

fn invert_cmp(op: CmpOp) -> CmpOp {
    match op {
        CmpOp::Eq => CmpOp::Ne,
        CmpOp::Ne => CmpOp::Eq,
        CmpOp::Lt => CmpOp::Ge,
        CmpOp::Le => CmpOp::Gt,
        CmpOp::Gt => CmpOp::Le,
        CmpOp::Ge => CmpOp::Lt,
    }
}

fn returned(f: &Func, cfg: &Cfg, b: u32) -> u32 {
    let x = &cfg.blocks[b as usize];
    if x.copied {
        x.ret
    } else if let Term::Return(Some(v)) = f.blocks[b as usize].term {
        v.0
    } else {
        NONE
    }
}

/// If `v` is a constant-like SSA node, return its `Con`.
fn const_of(f: &Func, v: Value) -> Option<Con> {
    let n = f.node(v);
    Some(match n.op {
        Op::Const(bits) => {
            if n.ty.is_float() {
                Con::Num(bits)
            } else {
                Con::Num(canon(n.ty, bits))
            }
        }
        Op::SlotAddr(s) => Con::Slot(s.0, 0),
        Op::StrAddr(s) => Con::Str(s),
        Op::TableAddr(t) => Con::Table(t),
        Op::FnAddr(sym) => Con::Func(sym.0),
        _ => return None,
    })
}

fn slot_of(f: &Func, v: Value) -> Option<u32> {
    match f.node(v).op {
        Op::SlotAddr(s) => Some(s.0),
        _ => None,
    }
}

/// Returns `Some(imm32)` if `b` is a `Const` that fits in a signed 32-bit x86-64 immediate
/// for 32/64-bit ops (`match_addr`, `BranchTest`, etc.).
fn int_imm32(f: &Func, ty: Ty, b: Value) -> Option<i32> {
    if ty.bits() < 32 {
        return None;
    }
    let Op::Const(c) = f.node(b).op else { return None };
    if ty.bits() == 32 {
        Some(c as u32 as i32)
    } else if (c as i32) as i64 as u64 == c {
        Some(c as i32)
    } else {
        None
    }
}

/// Returns `Some(imm32)` if `b` can be used as a 32-bit immediate for `IntBinImm(op, ty, trap)`.
/// Supports 8/16-bit for bitwise ops and non-trapping Add/Sub, plus 32/64-bit.
fn int_bin_imm32(f: &Func, op: BinOp, ty: Ty, b: Value, trap: bool) -> Option<i32> {
    if ty.is_float() {
        return None;
    }
    let Op::Const(c) = f.node(b).op else { return None };
    if ty.bits() < 32 {
        if trap && matches!(op, BinOp::Add | BinOp::Sub) {
            return None;
        }
        return Some(canon(ty, c) as u32 as i32);
    }
    if ty.bits() == 32 {
        Some(c as u32 as i32)
    } else if (c as i32) as i64 as u64 == c {
        Some(c as i32)
    } else {
        None
    }
}

/// Folds unsigned 64-bit comparisons against `isize::MAX` / `isize::MAX + 1` (used in every
/// `Vec`/`String` allocation check) into signed `i64` comparisons against `0` (`test r, r; js/jns`).
fn cmp_imm_plan(f: &Func, op: CmpOp, ty: Ty, b: Value) -> Option<(CmpOp, Ty, i32)> {
    if let Some(imm) = cmp_imm32(f, ty, b) {
        return Some((op, ty, imm));
    }
    if !ty.is_float() && !ty.is_signed() && ty.bits() == 64 {
        let Op::Const(c) = f.node(b).op else { return None };
        return match (op, c) {
            (CmpOp::Ge, 0x8000_0000_0000_0000) | (CmpOp::Gt, 0x7FFF_FFFF_FFFF_FFFF) => {
                Some((CmpOp::Lt, Ty::I64, 0))
            }
            (CmpOp::Lt, 0x8000_0000_0000_0000) | (CmpOp::Le, 0x7FFF_FFFF_FFFF_FFFF) => {
                Some((CmpOp::Ge, Ty::I64, 0))
            }
            _ => None,
        };
    }
    None
}

/// Returns `Some(c)` if `len` is a non-negative constant that fits in `cmp r64, imm32`.
fn bounds_imm32(f: &Func, len: Value) -> Option<u32> {
    let Op::Const(c) = f.node(len).op else { return None };
    if c <= i32::MAX as u64 { Some(c as u32) } else { None }
}

/// Returns `Some(imm32)` if `b` can be compared directly against a GPR of integer type `ty`.
fn cmp_imm32(f: &Func, ty: Ty, b: Value) -> Option<i32> {
    if ty.is_float() {
        return None;
    }
    let Op::Const(bits) = f.node(b).op else { return None };
    let c = canon(ty, bits);
    if ty.bits() <= 32 {
        Some(c as u32 as i32)
    } else if (c as i32) as i64 as u64 == c {
        Some(c as i32)
    } else {
        None
    }
}

/// Returns `Some(imm32)` if `ty` multiply by `b` can use 3-operand `imul_rri` (or `lea` for 3/5/9).
fn mul_imm32(f: &Func, ty: Ty, b: Value, trap: bool) -> Option<i32> {
    if ty.bits() < 32 || (trap && !ty.is_signed()) {
        return None;
    }
    int_imm32(f, ty, b)
}

/// Returns `Some(imm32)` if integer constant `val` can be stored directly via `mov [mem], imm`.
fn store_imm32(f: &Func, ty: Ty, val: Value) -> Option<i32> {
    if ty.is_float() {
        return None;
    }
    let Op::Const(bits) = f.node(val).op else { return None };
    if ty.bits() <= 32 {
        Some(bits as u32 as i32)
    } else if (bits as i32) as i64 as u64 == bits {
        Some(bits as i32)
    } else {
        None
    }
}

fn shift_const(f: &Func, ty: Ty, b: Value, trap: bool) -> Option<u8> {
    let Op::Const(c) = f.node(b).op else { return None };
    let bits = ty.bits() as u64;
    if trap && c >= bits {
        return None;
    }
    Some((c & (bits - 1)) as u8)
}

/// If `v` is a 64-bit unchecked scaled index (`idx << k` for `k in 1..=3` or `idx * {2,4,8}`),
/// return `(idx, scale_shift)`.
fn match_scaled(f: &Func, v: Value) -> Option<(Value, u8)> {
    let n = f.node(v);
    if n.ty.bits() != 64 || n.ty.is_float() {
        return None;
    }
    match n.op {
        Op::Bin { op: BinOp::Shl, a, b, trap: false, .. } => {
            if let Op::Const(k) = f.node(b).op
                && (1..=3).contains(&k)
                && slot_of(f, a).is_none()
            {
                return Some((a, k as u8));
            }
        }
        Op::Bin { op: BinOp::Mul, a, b, trap: false, .. } => {
            let check = |x, y| {
                if slot_of(f, x).is_some() {
                    return None;
                }
                match f.node(y).op {
                    Op::Const(2) => Some((x, 1)),
                    Op::Const(4) => Some((x, 2)),
                    Op::Const(8) => Some((x, 3)),
                    _ => None,
                }
            };
            if let Some(r) = check(a, b).or_else(|| check(b, a)) {
                return Some(r);
            }
        }
        _ => {}
    }
    None
}

#[derive(Clone, Copy)]
enum AddrPlan {
    Slot { slot: u32, disp: i32 },
    SlotIdx { slot: u32, idx: Value, scale: u8, disp: i32 },
    Base { base: Value, disp: i32 },
    BaseIdx { base: Value, idx: Value, scale: u8, disp: i32 },
}

/// Decomposes `addr + off` into an x86-64 addressing mode (`[base + idx*(1<<scale) + disp]`).
/// Returns the plan and the optional outer `Add` node whose use was absorbed.
fn match_addr(f: &Func, addr: Value, off: i32) -> (AddrPlan, Option<Value>) {
    if let Some(slot) = slot_of(f, addr) {
        return (AddrPlan::Slot { slot, disp: off }, None);
    }
    let n = f.node(addr);
    if n.ty.bits() == 64
        && let Op::Bin { op: BinOp::Add, a, b, trap: false, .. } = n.op
    {
        // Case 1: `x + const_i32`
        if let Some(c) = int_imm32(f, n.ty, b)
            && let Some(disp) = off.checked_add(c)
        {
            if let Some(slot) = slot_of(f, a) {
                return (AddrPlan::Slot { slot, disp }, Some(addr));
            }
            return (AddrPlan::Base { base: a, disp }, Some(addr));
        }
        if let Some(c) = int_imm32(f, n.ty, a)
            && let Some(disp) = off.checked_add(c)
        {
            if let Some(slot) = slot_of(f, b) {
                return (AddrPlan::Slot { slot, disp }, Some(addr));
            }
            return (AddrPlan::Base { base: b, disp }, Some(addr));
        }
        // Case 2: `base + (idx << k)` or `(idx << k) + base`
        if let Some((idx, scale)) = match_scaled(f, b) {
            if let Some(slot) = slot_of(f, a) {
                return (AddrPlan::SlotIdx { slot, idx, scale, disp: off }, Some(addr));
            }
            return (AddrPlan::BaseIdx { base: a, idx, scale, disp: off }, Some(addr));
        }
        if let Some((idx, scale)) = match_scaled(f, a) {
            if let Some(slot) = slot_of(f, b) {
                return (AddrPlan::SlotIdx { slot, idx, scale, disp: off }, Some(addr));
            }
            return (AddrPlan::BaseIdx { base: b, idx, scale, disp: off }, Some(addr));
        }
        // Case 3: `base + idx` (scale = 1)
        if let Some(slot) = slot_of(f, a) {
            if slot_of(f, b).is_none() {
                return (AddrPlan::SlotIdx { slot, idx: b, scale: 0, disp: off }, Some(addr));
            }
        } else if let Some(slot) = slot_of(f, b) {
            return (AddrPlan::SlotIdx { slot, idx: a, scale: 0, disp: off }, Some(addr));
        } else {
            return (AddrPlan::BaseIdx { base: a, idx: b, scale: 0, disp: off }, Some(addr));
        }
    }
    (AddrPlan::Base { base: addr, disp: off }, None)
}

#[derive(Clone, Copy)]
enum BranchPlan {
    Cmp { a: Value, b: Value, op: CmpOp, ty: Ty },
    CmpImm { a: Value, op: CmpOp, ty: Ty, imm: i32 },
    Test { a: Value, ty: Ty, imm: i32, invert: bool },
    And { a: Value, b: Value, invert: bool },
    FpCmp { a: Value, b: Value, op: CmpOp, single: bool },
}

#[derive(Clone, Copy)]
enum LeaPlan {
    BaseIdx { base: Value, idx: Value, scale: u8 },
    SlotIdx { slot: u32, idx: Value, scale: u8 },
}

#[derive(Clone, Copy)]
enum PktPlan {
    PktSlotIdx { slot: u32, idx: Value, scale: u8, disp: i32 },
    PktBaseIdx { base: Value, idx: Value, scale: u8, disp: i32 },
    VecSlotIdx { slot_a: u32, disp_a: i32, slot_b: u32, disp_b: i32, idx: Value, scale: u8 },
    VecBaseIdx { base_a: Value, disp_a: i32, base_b: Option<Value>, disp_b: i32, idx: Value, scale: u8 },
}

#[derive(Clone, Copy)]
enum SelectPlan {
    Cmp { op: CmpOp, cmp_ty: Ty },
    CmpImm { op: CmpOp, cmp_ty: Ty, imm: i32, x: Value },
}

pub fn run(is: &mut Isel, f: &Func, cfg: &Cfg) {
    let (n, blocks) = (f.nodes.len(), cfg.blocks.len());
    is.expressions = false;
    is.vectors = false;
    is.code.clear();
    is.vregs.clear();
    is.pool.clear();
    is.calls.clear();
    is.prints.clear();
    is.traps.clear();
    is.places.clear();
    is.copies.clear();
    is.edge_moves.clear();
    is.params.clear();
    is.clobbers.clear();
    is.x64_ops.clear();
    is.spans.clear();
    is.spans.resize(blocks, Span::default());
    is.edges.clear();
    is.edges.resize(blocks, [Span::default(); 2]);
    is.vreg_of.clear();
    is.vreg_of.resize(n, NONE);
    is.slot_used.clear();
    is.slot_used.resize(f.slots.len(), false);

    // Pre-pass 1: raw SSA use counts and defining block for every reachable node.
    let mut raw_uses = vec![0u32; n];
    let mut def_block = vec![NONE; n];
    for &b in &cfg.rpo {
        if (b as usize) < f.blocks.len() {
            for &v in &f.blocks[b as usize].nodes {
                def_block[v.0 as usize] = b;
                f.node(v).op.operands(&f.pool, |u| raw_uses[u.0 as usize] += 1);
            }
        }
        match cfg.blocks[b as usize].end {
            End::Branch => {
                if let Term::Branch { cond, .. } = f.blocks[b as usize].term {
                    raw_uses[cond.0 as usize] += 1;
                }
            }
            End::Ret => {
                let v = returned(f, cfg, b);
                if v != NONE {
                    raw_uses[v as usize] += 1;
                }
            }
            _ => {}
        }
        for k in 0..cfg.succs(b).len() {
            for &v in cfg.args(f, b, k) {
                raw_uses[v.0 as usize] += 1;
            }
        }
    }

    // Pre-pass 2: plan fusions (Branch, Select, Load/Store/Packet SIB addresses, LeaIdx).
    let mut fused_dead = vec![false; n];
    let mut branch_plan: Vec<Option<BranchPlan>> = vec![None; blocks];
    let mut select_plan: Vec<Option<SelectPlan>> = vec![None; n];
    let mut addr_plan: Vec<Option<AddrPlan>> = vec![None; n];
    let mut lea_plan: Vec<Option<LeaPlan>> = vec![None; n];
    let mut pkt_plan: Vec<Option<PktPlan>> = vec![None; n];
    let mut absorbed_addr = vec![0u32; n];
    // The last add of a run of widening sums -> the first `Packet::Sum`.
    let mut sums_plan: Vec<Option<Value>> = vec![None; n];

    // 2a. Branch fusion.
    for &b in &cfg.rpo {
        if cfg.blocks[b as usize].end != End::Branch {
            continue;
        }
        let Term::Branch { cond, .. } = f.blocks[b as usize].term else { continue };
        let (cval, not_val, inverted) = if raw_uses[cond.0 as usize] == 1
            && def_block[cond.0 as usize] == b
            && let Op::Not(inner) = f.node(cond).op
            && f.ty(cond) == Ty::Bool
        {
            (inner, Some(cond), true)
        } else {
            (cond, None, false)
        };
        if raw_uses[cval.0 as usize] != 1 || def_block[cval.0 as usize] != b {
            continue;
        }
        if let Op::Bin { op: BinOp::And, a, b: cb, trap: false, .. } = f.node(cval).op
            && f.ty(cval) == Ty::Bool
        {
            branch_plan[b as usize] = Some(BranchPlan::And { a, b: cb, invert: inverted });
            fused_dead[cval.0 as usize] = true;
            if let Some(nv) = not_val {
                fused_dead[nv.0 as usize] = true;
            }
            continue;
        }
        if let Op::Cmp { op, a, b: cb } = f.node(cval).op {
            let cmp_ty = f.ty(a);
            if cmp_ty.is_float() {
                if !inverted {
                    branch_plan[b as usize] = Some(BranchPlan::FpCmp {
                        a,
                        b: cb,
                        op,
                        single: cmp_ty == Ty::F32,
                    });
                    fused_dead[cval.0 as usize] = true;
                }
            } else {
                let op = if inverted { invert_cmp(op) } else { op };
                // Check `(x & imm) == 0` / `!= 0` -> `test x, imm`.
                if matches!(op, CmpOp::Eq | CmpOp::Ne)
                    && matches!(f.node(cb).op, Op::Const(0))
                    && raw_uses[a.0 as usize] == 1
                    && def_block[a.0 as usize] == b
                    && let Op::Bin { op: BinOp::And, a: x, b: m, trap: false, .. } = f.node(a).op
                    && let Some(mask) = int_imm32(f, cmp_ty, m)
                {
                    branch_plan[b as usize] = Some(BranchPlan::Test {
                        a: x,
                        ty: cmp_ty,
                        imm: mask,
                        invert: op == CmpOp::Eq,
                    });
                    fused_dead[cval.0 as usize] = true;
                    fused_dead[a.0 as usize] = true;
                    if let Some(nv) = not_val {
                        fused_dead[nv.0 as usize] = true;
                    }
                    continue;
                }
                if let Some((op, ty, imm)) = cmp_imm_plan(f, op, cmp_ty, cb) {
                    branch_plan[b as usize] = Some(BranchPlan::CmpImm { a, op, ty, imm });
                } else if let Some((op, ty, imm)) = cmp_imm_plan(f, flip_cmp(op), cmp_ty, a) {
                    branch_plan[b as usize] = Some(BranchPlan::CmpImm { a: cb, op, ty, imm });
                } else {
                    branch_plan[b as usize] = Some(BranchPlan::Cmp { a, b: cb, op, ty: cmp_ty });
                }
                fused_dead[cval.0 as usize] = true;
                if let Some(nv) = not_val {
                    fused_dead[nv.0 as usize] = true;
                }
            }
        }
    }

    // 2b. Select (`cmov`) fusion and Load/Store/Packet/Vector SIB address matching.
    for &b in &cfg.rpo {
        if (b as usize) >= f.blocks.len() {
            continue;
        }
        for &v in &f.blocks[b as usize].nodes {
            if fused_dead[v.0 as usize] {
                continue;
            }
            let node = *f.node(v);
            match node.op {
                Op::Select { cond, a, b: sb }
                    if !node.ty.is_float()
                        && raw_uses[cond.0 as usize] == 1
                        && def_block[cond.0 as usize] == b
                        && !fused_dead[cond.0 as usize] =>
                {
                    if let Op::Cmp { op, a: ca, b: cb } = f.node(cond).op {
                        let cmp_ty = f.ty(ca);
                        if !cmp_ty.is_float() {
                            if (ca, cb) == (a, sb) {
                                select_plan[v.0 as usize] = Some(SelectPlan::Cmp { op, cmp_ty });
                                fused_dead[cond.0 as usize] = true;
                            } else if (ca, cb) == (sb, a) {
                                select_plan[v.0 as usize] = Some(SelectPlan::Cmp { op: flip_cmp(op), cmp_ty });
                                fused_dead[cond.0 as usize] = true;
                            } else if let Some((op, ty, imm)) = cmp_imm_plan(f, op, cmp_ty, cb) && const_of(f, ca).is_none() {
                                select_plan[v.0 as usize] = Some(SelectPlan::CmpImm { op, cmp_ty: ty, imm, x: ca });
                                fused_dead[cond.0 as usize] = true;
                            } else if let Some((op, ty, imm)) = cmp_imm_plan(f, flip_cmp(op), cmp_ty, ca) && const_of(f, cb).is_none() {
                                select_plan[v.0 as usize] = Some(SelectPlan::CmpImm {
                                    op,
                                    cmp_ty: ty,
                                    imm,
                                    x: cb,
                                });
                                fused_dead[cond.0 as usize] = true;
                            }
                        }
                    }
                }
                Op::Load { addr, off } => {
                    let (plan, absorbed) = match_addr(f, addr, off);
                    addr_plan[v.0 as usize] = Some(plan);
                    if let Some(u) = absorbed {
                        absorbed_addr[u.0 as usize] += 1;
                    }
                }
                Op::Store { addr, off, .. } => {
                    let (plan, absorbed) = match_addr(f, addr, off);
                    addr_plan[v.0 as usize] = Some(plan);
                    if let Some(u) = absorbed {
                        absorbed_addr[u.0 as usize] += 1;
                    }
                }
                Op::Packet { kind, a, .. } if kind != pon_ssa::Packet::Copy => {
                    let (plan, absorbed) = match_addr(f, a, 0);
                    match plan {
                        AddrPlan::SlotIdx { slot, idx, scale, disp } => {
                            pkt_plan[v.0 as usize] = Some(PktPlan::PktSlotIdx { slot, idx, scale, disp });
                            if let Some(u) = absorbed { absorbed_addr[u.0 as usize] += 1; }
                        }
                        AddrPlan::BaseIdx { base, idx, scale, disp } => {
                            pkt_plan[v.0 as usize] = Some(PktPlan::PktBaseIdx { base, idx, scale, disp });
                            if let Some(u) = absorbed { absorbed_addr[u.0 as usize] += 1; }
                        }
                        _ => {}
                    }
                }
                Op::Vector { e, a, b: vb, .. } if !e.0.contains(&pon_ssa::Lane::C) => {
                    let uses_b_ptr = e.0.contains(&pon_ssa::Lane::B);
                    let uses_c_scalar = e.0.contains(&pon_ssa::Lane::ScalarC) || e.0.contains(&pon_ssa::Lane::Index);
                    let (pa, abs_a) = match_addr(f, a, 0);
                    if uses_b_ptr {
                        let (pb, abs_b) = match_addr(f, vb, 0);
                        match (pa, pb) {
                            (
                                AddrPlan::SlotIdx { slot: sa, idx: ia, scale: sca, disp: da },
                                AddrPlan::SlotIdx { slot: sb, idx: ib, scale: scb, disp: db },
                            ) if ia == ib && sca == scb => {
                                pkt_plan[v.0 as usize] = Some(PktPlan::VecSlotIdx {
                                    slot_a: sa, disp_a: da, slot_b: sb, disp_b: db, idx: ia, scale: sca,
                                });
                                if let Some(u) = abs_a { absorbed_addr[u.0 as usize] += 1; }
                                if let Some(u) = abs_b { absorbed_addr[u.0 as usize] += 1; }
                            }
                            (
                                AddrPlan::BaseIdx { base: ba, idx: ia, scale: sca, disp: da },
                                AddrPlan::BaseIdx { base: bb, idx: ib, scale: scb, disp: db },
                            ) if ia == ib && sca == scb && !uses_c_scalar => {
                                pkt_plan[v.0 as usize] = Some(PktPlan::VecBaseIdx {
                                    base_a: ba, disp_a: da, base_b: Some(bb), disp_b: db, idx: ia, scale: sca,
                                });
                                if let Some(u) = abs_a { absorbed_addr[u.0 as usize] += 1; }
                                if let Some(u) = abs_b { absorbed_addr[u.0 as usize] += 1; }
                            }
                            _ => {}
                        }
                    } else {
                        match pa {
                            AddrPlan::SlotIdx { slot: sa, idx: ia, scale: sca, disp: da } => {
                                pkt_plan[v.0 as usize] = Some(PktPlan::VecSlotIdx {
                                    slot_a: sa, disp_a: da, slot_b: NONE, disp_b: 0, idx: ia, scale: sca,
                                });
                                if let Some(u) = abs_a { absorbed_addr[u.0 as usize] += 1; }
                            }
                            AddrPlan::BaseIdx { base: ba, idx: ia, scale: sca, disp: da } if !uses_c_scalar => {
                                pkt_plan[v.0 as usize] = Some(PktPlan::VecBaseIdx {
                                    base_a: ba, disp_a: da, base_b: None, disp_b: 0, idx: ia, scale: sca,
                                });
                                if let Some(u) = abs_a { absorbed_addr[u.0 as usize] += 1; }
                            }
                            _ => {}
                        }
                    }
                }
                _ => {}
            }
        }
    }

    // Any address `Add` whose uses were ALL folded into Load/Store/Packet addressing modes becomes dead.
    for i in 0..n {
        if absorbed_addr[i] > 0 && absorbed_addr[i] == raw_uses[i] {
            fused_dead[i] = true;
        }
    }

    for &b in &cfg.rpo {
        if (b as usize) >= f.blocks.len() {
            continue;
        }
        let nodes = &f.blocks[b as usize].nodes;
        for at in 0..nodes.len() {
            if let Some(run) = sums_at(f, nodes, at, &raw_uses) {
                sums_plan[nodes[at].0 as usize] = Some(run[0]);
                fused_dead[run[0].0 as usize] = true;
                for three in run[1..run.len() - 1].chunks(3) {
                    // The address stays if something else needs it.
                    for v in &three[1..] {
                        fused_dead[v.0 as usize] = true;
                    }
                }
            }
        }
    }

    // 2c. Non-folded `base + (idx << k)` / `slot + (idx << k)` -> 3-address `LeaIdx` / `LeaSlotIdx`.
    for &b in &cfg.rpo {
        if (b as usize) >= f.blocks.len() {
            continue;
        }
        for &v in &f.blocks[b as usize].nodes {
            if fused_dead[v.0 as usize] {
                continue;
            }
            let node = *f.node(v);
            if node.ty.bits() == 64
                && let Op::Bin { op: BinOp::Add, a, b: rb, trap: false, .. } = node.op
            {
                if let Some((idx, scale)) = match_scaled(f, rb) {
                    if let Some(slot) = slot_of(f, a) {
                        lea_plan[v.0 as usize] = Some(LeaPlan::SlotIdx { slot, idx, scale });
                    } else {
                        lea_plan[v.0 as usize] = Some(LeaPlan::BaseIdx { base: a, idx, scale });
                    }
                } else if let Some((idx, scale)) = match_scaled(f, a) {
                    if let Some(slot) = slot_of(f, rb) {
                        lea_plan[v.0 as usize] = Some(LeaPlan::SlotIdx { slot, idx, scale });
                    } else {
                        lea_plan[v.0 as usize] = Some(LeaPlan::BaseIdx { base: rb, idx, scale });
                    }
                }
            }
        }
    }

    // Pre-pass 3: compute post-fusion `uses` and `need_vreg` in reverse RPO so newly dead
    // intermediates (e.g. a `Shl` only used by a dead `Add`) are automatically eliminated too.
    let mut uses = vec![0u32; n];
    let mut need_vreg = vec![false; n];
    for &b in cfg.rpo.iter().rev() {
        for k in 0..cfg.succs(b).len() {
            for &v in cfg.args(f, b, k) {
                uses[v.0 as usize] += 1;
            }
        }
        match cfg.blocks[b as usize].end {
            End::Branch => match branch_plan[b as usize] {
                Some(BranchPlan::Cmp { a, b: cb, .. }) | Some(BranchPlan::And { a, b: cb, .. }) => {
                    uses[a.0 as usize] += 1;
                    uses[cb.0 as usize] += 1;
                    need_vreg[a.0 as usize] = true;
                    need_vreg[cb.0 as usize] = true;
                }
                Some(BranchPlan::CmpImm { a, .. }) | Some(BranchPlan::Test { a, .. }) => {
                    uses[a.0 as usize] += 1;
                    need_vreg[a.0 as usize] = true;
                }
                Some(BranchPlan::FpCmp { a, b: cb, .. }) => {
                    uses[a.0 as usize] += 1;
                    uses[cb.0 as usize] += 1;
                    need_vreg[a.0 as usize] = true;
                    need_vreg[cb.0 as usize] = true;
                }
                None => {
                    if let Term::Branch { cond, .. } = f.blocks[b as usize].term && !matches!(f.node(cond).op, Op::CallC { f: CFn::Landing, .. }) {
                        uses[cond.0 as usize] += 1;
                        need_vreg[cond.0 as usize] = true;
                    }
                }
            },
            End::Ret => {
                let v = returned(f, cfg, b);
                if v != NONE {
                    uses[v as usize] += 1;
                }
            }
            _ => {}
        }
        if (b as usize) < f.blocks.len() {
            for &v in f.blocks[b as usize].nodes.iter().rev() {
                if fused_dead[v.0 as usize] {
                    continue;
                }
                let node = *f.node(v);
                if uses[v.0 as usize] == 0 && !node.op.has_effect(node.ty) {
                    fused_dead[v.0 as usize] = true;
                    continue;
                }
                if let Some(first) = sums_plan[v.0 as usize] {
                    mark_live_and_regs(f, first, None, None, None, pkt_plan[first.0 as usize], &mut uses, &mut need_vreg);
                    continue;
                }
                mark_live_and_regs(
                    f,
                    v,
                    select_plan[v.0 as usize],
                    addr_plan[v.0 as usize],
                    lea_plan[v.0 as usize],
                    pkt_plan[v.0 as usize],
                    &mut uses,
                    &mut need_vreg,
                );
            }
        }
    }

    let low = low_bits(f, cfg, &uses, &fused_dead);
    let dirty = garbage(f, cfg, &low);
    let folded = fold_loads(f, cfg, &uses, &def_block, &fused_dead, &mut branch_plan, &lea_plan);

    // Create vregs for all used block parameters up front so edge_moves can reference forward blocks.
    for &b in &cfg.rpo {
        if (b as usize) < f.blocks.len() {
            for &p in &f.blocks[b as usize].params {
                if uses[p.0 as usize] > 0 {
                    ensure_vreg(is, f, p);
                }
            }
        }
    }

    // Record incoming parameter locations for block 0.
    let mut ni = 0usize;
    let mut nf = 0u32;
    for &p in &f.blocks[0].params {
        let loc = if f.ty(p).is_float() {
            let r = FLOAT + nf;
            nf += 1;
            r
        } else {
            let r = if ni < 6 {
                INT_ARG_REGS[ni]
            } else {
                PARAM_STACK | (ni - 6) as u32
            };
            ni += 1;
            r
        };
        is.params.push((is.vreg_of[p.0 as usize], loc));
    }

    // Emit blocks in layout order (`cfg.order`).
    let mut s = XSel {
        is,
        f,
        uses: &uses,
        need_vreg: &need_vreg,
        fused_dead: &fused_dead,
        branch_plan: &branch_plan,
        select_plan: &select_plan,
        addr_plan: &addr_plan,
        lea_plan: &lea_plan,
        pkt_plan: &pkt_plan,
        folded: &folded,
        sums_plan: &sums_plan,
        dirty: &dirty,
    };
    for &b in &cfg.order {
        s.emit_block(cfg, b);
    }
}

/// The run of widening sums that ends at `nodes[at]`: a sum of 16 bytes, then seven times an address,
/// a sum of 16 bytes there, and the add. (The ARM64 backend looks for the same run.) Or a run of two that
/// count numbers of 32 bits, or of four that count bytes.
fn sums_at<'a>(f: &Func, nodes: &'a [Value], at: usize, raw_uses: &[u32]) -> Option<&'a [Value]> {
    let Op::Bin { op: BinOp::Add, b: last, .. } = f.node(nodes[at]).op else { return None };
    let Op::Packet { kind, lane, b: than, .. } = f.node(last).op else { return None };
    let n = match kind {
        pon_ssa::Packet::Sum if lane == Ty::U32 && f.ty(last).bits() == 64 => 8,
        pon_ssa::Packet::Count(_) if lane.bits() == 32 => 2,
        pon_ssa::Packet::Count(_) if lane.size() == 1 => 4,
        _ => return None,
    };
    let run = &nodes[at.checked_sub(3 * (n - 1))?..=at];
    let packet = |v: Value| match f.node(v).op {
        Op::Packet { kind: k, lane: l, a, b } if (k, l, b) == (kind, lane, than) && raw_uses[v.0 as usize] == 1 => Some(a),
        _ => None,
    };
    let base = packet(run[0])?;
    for k in 1..n {
        let (prev, addr, part, sum) = (run[3 * k - 3], run[3 * k - 2], run[3 * k - 1], run[3 * k]);
        let Op::Bin { op: BinOp::Add, a, b, trap: false, .. } = f.node(sum).op else { return None };
        if a != prev || b != part || raw_uses[prev.0 as usize] != 1 || packet(part)? != addr {
            return None;
        }
        let Op::Bin { op: BinOp::Add, a, b, trap: false, .. } = f.node(addr).op else { return None };
        if a != base || f.node(b).op != Op::Const(16 * k as u64) {
            return None;
        }
    }
    Some(run)
}

/// Values of 8 and 16 bits whose users all look at these bits only: nothing has to extend them.
fn low_bits(f: &Func, cfg: &Cfg, uses: &[u32], fused_dead: &[bool]) -> Vec<bool> {
    let mut low: Vec<bool> = f.nodes.iter().map(|n| !n.ty.is_float() && n.ty.size() < 4).collect();
    // A comparison of bytes looks at bytes, others at 32 bits or more.
    let bytes = |v: Value| f.ty(v).size() == 1;
    for &b in cfg.rpo.iter().rev() {
        for k in 0..cfg.succs(b).len() {
            for &v in cfg.args(f, b, k) {
                low[v.0 as usize] = false;
            }
        }
        if cfg.blocks[b as usize].end == End::Ret {
            let v = returned(f, cfg, b);
            if v != NONE {
                low[v as usize] = false;
            }
        }
        if (b as usize) >= f.blocks.len() {
            continue;
        }
        // The condition of a branch is tested as a byte.
        for &v in f.blocks[b as usize].nodes.iter().rev() {
            let i = v.0 as usize;
            let ty = f.ty(v);
            let narrow = !ty.is_float() && ty.size() < 4;
            // A dead node may be part of a branch or `Select`, which does the same as the node would.
            let gone = fused_dead[i] && uses[i] == 0;
            match f.node(v).op {
                Op::Bin { op: BinOp::And, .. } if gone && ty == Ty::Bool => {}
                // Part of a test with a mask, which looks at 32 bits.
                Op::Bin { op: BinOp::And, a, b, .. } if gone && narrow => {
                    low[a.0 as usize] = false;
                    low[b.0 as usize] = false;
                }
                Op::Cmp { a, b, .. } if !f.ty(a).is_float() => {
                    if !bytes(a) {
                        low[a.0 as usize] = false;
                        low[b.0 as usize] = false;
                    }
                }
                // The operation has the size of its type, or gives garbage above it as well.
                Op::Bin { op: BinOp::Add | BinOp::Sub, .. } if narrow => {}
                Op::Bin { op: BinOp::And | BinOp::Or | BinOp::Xor, a, b, .. } if narrow => {
                    low[a.0 as usize] &= low[i];
                    low[b.0 as usize] &= low[i];
                }
                Op::Bin { op: BinOp::Mul, a, b, trap: false, .. } if narrow => {
                    low[a.0 as usize] &= low[i];
                    low[b.0 as usize] &= low[i];
                }
                Op::Bin { op: BinOp::Shl | BinOp::Shr, b, trap, .. }
                    if narrow && matches!(shift_const(f, ty, b, trap), Some(1..)) => {
                    low[b.0 as usize] = false;
                }
                Op::Cast(a) if !ty.is_float() && f.ty(a).size() < 4 && f.ty(a) != ty => {}
                Op::Select { a, b, .. } if narrow => {
                    low[a.0 as usize] &= low[i];
                    low[b.0 as usize] &= low[i];
                }
                Op::Select { a, b, .. } => {
                    low[a.0 as usize] = false;
                    low[b.0 as usize] = false;
                }
                Op::Store { addr, .. } => low[addr.0 as usize] = false,
                _ => f.node(v).op.operands(&f.pool, |u| low[u.0 as usize] = false),
            }
        }
    }
    low
}

/// Which of the values in `low` have garbage above their bits.
fn garbage(f: &Func, cfg: &Cfg, low: &[bool]) -> Vec<bool> {
    let mut dirty = vec![false; f.nodes.len()];
    for &b in &cfg.rpo {
        if (b as usize) >= f.blocks.len() {
            continue;
        }
        for &v in &f.blocks[b as usize].nodes {
            let i = v.0 as usize;
            if !low[i] {
                continue;
            }
            dirty[i] = match f.node(v).op {
                Op::Bin { op: BinOp::Add | BinOp::Sub | BinOp::Mul | BinOp::Shl, trap, .. } => !trap,
                Op::Bin { op: BinOp::And | BinOp::Or | BinOp::Xor, a, b, .. } | Op::Select { a, b, .. } => {
                    dirty[a.0 as usize] || dirty[b.0 as usize]
                }
                Op::Cmp { a, .. } => !f.ty(a).is_float(),
                Op::Cast(a) => {
                    let from = f.ty(a);
                    !from.is_float() && const_of(f, a).is_none() && from.size() >= f.ty(v).size()
                }
                _ => false,
            };
        }
    }
    dirty
}

/// Whether the bits 32 to 63 of the register of `v` (not 64 bits wide) are surely zero. Values of type
/// I32 and those that come from other functions make no promise.
fn upper_is_zero(f: &Func, v: Value) -> bool {
    match f.node(v).op {
        Op::Load { .. } | Op::Cmp { .. } => true,
        Op::Bin { op: BinOp::Add | BinOp::Sub | BinOp::And | BinOp::Or | BinOp::Xor, .. } => true,
        Op::Cast(a) => f.ty(v) != Ty::I32 && !f.ty(a).is_float(),
        _ => false,
    }
}

/// Whether the cast of `a` to `to` leaves the register as it is.
fn same_register(f: &Func, v: Value, a: Value, dirty: &[bool]) -> bool {
    let (from, to) = (f.ty(a), f.ty(v));
    if from.is_float() || to.is_float() || const_of(f, a).is_some() {
        return false;
    }
    if dirty[v.0 as usize] {
        return true;
    }
    if dirty[a.0 as usize] {
        return false;
    }
    match (from.bits(), to.bits()) {
        (64, 64) => true,
        (64, 32) => to == Ty::I32,
        (n, 32 | 64) if n <= 32 => {
            to == Ty::I32 || ((to == Ty::U32 || !from.is_signed()) && upper_is_zero(f, a))
        }
        _ => false,
    }
}

/// Finds the loads that can be the memory operand of their only user. Nothing between the two may
/// write to memory.
fn fold_loads(
    f: &Func,
    cfg: &Cfg,
    uses: &[u32],
    def_block: &[u32],
    fused_dead: &[bool],
    branch_plan: &mut [Option<BranchPlan>],
    lea_plan: &[Option<LeaPlan>],
) -> Vec<bool> {
    let mut folded = vec![false; f.nodes.len()];
    let mut pos = vec![0u32; f.nodes.len()];
    for &b in &cfg.rpo {
        if (b as usize) >= f.blocks.len() {
            continue;
        }
        let nodes = &f.blocks[b as usize].nodes;
        // The first node after the last one that may write.
        let mut from = 0;
        let can = |v: Value, at: u32, from: u32, pos: &[u32]| {
            let i = v.0 as usize;
            matches!(f.node(v).op, Op::Load { .. })
                && uses[i] == 1
                && !fused_dead[i]
                && def_block[i] == b
                && pos[i] >= from
                && at - pos[i] <= MAX_FOLD
        };
        for (at, &v) in nodes.iter().enumerate() {
            let at = at as u32;
            pos[v.0 as usize] = at;
            let node = f.node(v);
            match node.op {
                Op::Bin { op, a, b: rb, trap, .. } => {
                    if fused_dead[v.0 as usize] || lea_plan[v.0 as usize].is_some() {
                        continue;
                    }
                    let ty = node.ty;
                    // An operand of 16 bytes in memory would have to be aligned.
                    if ty.is_vector() {
                        continue;
                    }
                    let comm = match op {
                        BinOp::Add => true,
                        // Without the forms that need rax and rdx.
                        BinOp::Mul => {
                            if !ty.is_float()
                                && ((trap && !ty.is_signed())
                                    || mul_imm32(f, ty, rb, trap).is_some()
                                    || mul_imm32(f, ty, a, trap).is_some())
                            {
                                continue;
                            }
                            true
                        }
                        BinOp::And | BinOp::Or | BinOp::Xor => true,
                        BinOp::Sub => false,
                        BinOp::Div if ty.is_float() => false,
                        _ => continue,
                    };
                    if !ty.is_float()
                        && (ty.bits() < 32
                            || int_bin_imm32(f, op, ty, rb, trap).is_some()
                            || (comm && int_bin_imm32(f, op, ty, a, trap).is_some()))
                    {
                        continue;
                    }
                    if can(rb, at, from, &pos) {
                        folded[rb.0 as usize] = true;
                    } else if comm && can(a, at, from, &pos) {
                        folded[a.0 as usize] = true;
                    }
                }
                Op::Param | Op::Const(_) | Op::SlotAddr(_) | Op::StrAddr(_) | Op::TableAddr(_)
                | Op::FnAddr(_) | Op::Load { .. } | Op::Cmp { .. } | Op::Cast(_) | Op::Bits(_) | Op::Not(_)
                | Op::Neg { .. } | Op::Select { .. } | Op::Bounds { .. } | Op::MulHi { .. }
                | Op::DivUnchecked { .. } | Op::RemUnchecked { .. } | Op::Rotate { .. }
                | Op::Bit { .. } | Op::Half { .. } => {}
                Op::Join { b: rb, .. } => {
                    if node.ty == Ty::F64x2 && !fused_dead[v.0 as usize] && can(rb, at, from, &pos) {
                        folded[rb.0 as usize] = true;
                    }
                }
                _ => from = at + 1,
            }
        }
        let at = nodes.len() as u32;
        match &mut branch_plan[b as usize] {
            Some(BranchPlan::Cmp { a, b: rb, op, .. }) => {
                if can(*rb, at, from, &pos) {
                    folded[rb.0 as usize] = true;
                } else if can(*a, at, from, &pos) {
                    folded[a.0 as usize] = true;
                    (*a, *rb) = (*rb, *a);
                    *op = flip_cmp(*op);
                }
            }
            Some(BranchPlan::CmpImm { a, ty, imm, .. }) => {
                if can(*a, at, from, &pos) && (ty.bits() != 16 || i8::try_from(*imm).is_ok()) {
                    folded[a.0 as usize] = true;
                }
            }
            Some(BranchPlan::FpCmp { a, b: rb, op, .. }) => {
                if matches!(op, CmpOp::Lt | CmpOp::Le) {
                    // Only `b > a` and `b >= a` are false for NaN with one test.
                    if can(*a, at, from, &pos) {
                        folded[a.0 as usize] = true;
                        (*a, *rb) = (*rb, *a);
                        *op = flip_cmp(*op);
                    }
                } else if can(*rb, at, from, &pos) {
                    folded[rb.0 as usize] = true;
                } else if matches!(op, CmpOp::Eq | CmpOp::Ne) && can(*a, at, from, &pos) {
                    folded[a.0 as usize] = true;
                    (*a, *rb) = (*rb, *a);
                }
            }
            _ => {}
        }
    }
    folded
}

fn mark_live_and_regs(
    f: &Func,
    v: Value,
    sel_plan: Option<SelectPlan>,
    addr_p: Option<AddrPlan>,
    lea_p: Option<LeaPlan>,
    pkt_p: Option<PktPlan>,
    uses: &mut [u32],
    need: &mut [bool],
) {
    let node = *f.node(v);
    let mut use_reg = |u: Value| {
        uses[u.0 as usize] += 1;
        need[u.0 as usize] = true;
    };
    match lea_p {
        Some(LeaPlan::BaseIdx { base, idx, .. }) => {
            use_reg(base);
            use_reg(idx);
            return;
        }
        Some(LeaPlan::SlotIdx { idx, .. }) => {
            use_reg(idx);
            return;
        }
        None => {}
    }
    match node.op {
        Op::Param | Op::Const(_) | Op::SlotAddr(_) | Op::StrAddr(_) | Op::TableAddr(_)
        | Op::FnAddr(_) | Op::PrintStr(_) => {}
        Op::Call { .. } | Op::CallAt { .. } | Op::CallC { .. } | Op::Atomic { .. }
        | Op::PrintBytes { .. } | Op::PanicBytes { .. } | Op::Format { .. }
        | Op::FormatFixed { .. } | Op::Fma { .. } => {
            node.op.operands(&f.pool, |u| uses[u.0 as usize] += 1);
        }
        Op::Bounds { index, len, .. } => {
            use_reg(index);
            if bounds_imm32(f, len).is_none() {
                use_reg(len);
            }
        }
        Op::Packet { a, b, .. } => match pkt_p {
            Some(PktPlan::PktSlotIdx { idx, .. }) => {
                use_reg(idx);
                if let Some(u) = b { use_reg(u); }
            }
            Some(PktPlan::PktBaseIdx { base, idx, .. }) => {
                use_reg(base);
                use_reg(idx);
                if let Some(u) = b { use_reg(u); }
            }
            None => {
                use_reg(a);
                if let Some(u) = b { use_reg(u); }
            }
            _ => unreachable!(),
        },
        Op::Vector { e, a, b, c, .. } => match pkt_p {
            Some(PktPlan::VecSlotIdx { idx, .. }) => {
                use_reg(idx);
                if e.0.contains(&pon_ssa::Lane::ScalarB) { use_reg(b); }
                if e.0.contains(&pon_ssa::Lane::ScalarC) || e.0.contains(&pon_ssa::Lane::Index) { use_reg(c); }
            }
            Some(PktPlan::VecBaseIdx { base_a, base_b, idx, .. }) => {
                use_reg(base_a);
                use_reg(idx);
                if let Some(bb) = base_b {
                    use_reg(bb);
                } else if e.0.contains(&pon_ssa::Lane::ScalarB) {
                    use_reg(b);
                }
            }
            None => {
                use_reg(a);
                if b != a { use_reg(b); }
                if c != a { use_reg(c); }
            }
            _ => unreachable!(),
        },
        Op::PrintVal(a) => {
            uses[a.0 as usize] += 1;
            if !f.ty(a).is_float() && !matches!(f.node(a).op, Op::Const(_)) {
                need[a.0 as usize] = true;
            }
        }
        Op::PrintFixed { a, .. } => {
            use_reg(a);
        }
        Op::Load { .. } => match addr_p.unwrap() {
            AddrPlan::Slot { .. } => {}
            AddrPlan::SlotIdx { idx, .. } => use_reg(idx),
            AddrPlan::Base { base, .. } => use_reg(base),
            AddrPlan::BaseIdx { base, idx, .. } => {
                use_reg(base);
                use_reg(idx);
            }
        },
        Op::Store { a, .. } => {
            let val_ty = f.ty(a);
            let plan = addr_p.unwrap();
            let imm_ok = store_imm32(f, val_ty, a).is_some()
                && !matches!(plan, AddrPlan::SlotIdx { .. });
            match plan {
                AddrPlan::Slot { .. } => {}
                AddrPlan::SlotIdx { idx, .. } => use_reg(idx),
                AddrPlan::Base { base, .. } => use_reg(base),
                AddrPlan::BaseIdx { base, idx, .. } => {
                    use_reg(base);
                    use_reg(idx);
                }
            }
            if !imm_ok {
                use_reg(a);
            }
        }
        Op::Copy { to, from, size, .. } => {
            if size == 0 {
                return;
            }
            uses[to.0 as usize] += 1;
            uses[from.0 as usize] += 1;
            if size <= MAX_INLINE_COPY {
                if slot_of(f, to).is_none() {
                    need[to.0 as usize] = true;
                }
                if slot_of(f, from).is_none() {
                    need[from.0 as usize] = true;
                }
            }
        }
        Op::Bin { op, a, b, trap, .. } => {
            if op == BinOp::Rem && node.ty.is_float() {
                uses[a.0 as usize] += 1;
                uses[b.0 as usize] += 1;
                if node.ty == Ty::F32 {
                    need[a.0 as usize] = true;
                    need[b.0 as usize] = true;
                }
                return;
            }
            match op {
                BinOp::Add | BinOp::And | BinOp::Or | BinOp::Xor if !node.ty.is_float() => {
                    if int_bin_imm32(f, op, node.ty, b, trap).is_some() {
                        use_reg(a);
                    } else if int_bin_imm32(f, op, node.ty, a, trap).is_some() {
                        use_reg(b);
                    } else {
                        use_reg(a);
                        use_reg(b);
                    }
                }
                BinOp::Sub if !node.ty.is_float() => {
                    use_reg(a);
                    if int_bin_imm32(f, op, node.ty, b, trap).is_none() {
                        use_reg(b);
                    }
                }
                BinOp::Mul if !node.ty.is_float() => {
                    if mul_imm32(f, node.ty, b, trap).is_some() {
                        use_reg(a);
                    } else if mul_imm32(f, node.ty, a, trap).is_some() {
                        use_reg(b);
                    } else {
                        use_reg(a);
                        use_reg(b);
                    }
                }
                BinOp::Shl | BinOp::Shr => {
                    use_reg(a);
                    if shift_const(f, node.ty, b, trap).is_none() {
                        use_reg(b);
                    }
                }
                _ => {
                    use_reg(a);
                    use_reg(b);
                }
            }
        }
        Op::Cmp { op, a, b } => {
            let cmp_ty = f.ty(a);
            if !cmp_ty.is_float() && cmp_imm_plan(f, op, cmp_ty, b).is_some() {
                use_reg(a);
            } else if !cmp_ty.is_float() && cmp_imm_plan(f, flip_cmp(op), cmp_ty, a).is_some() {
                use_reg(b);
            } else {
                use_reg(a);
                use_reg(b);
            }
        }
        Op::Select { cond, a, b } => match sel_plan {
            Some(SelectPlan::Cmp { .. }) => {
                use_reg(a);
                use_reg(b);
            }
            Some(SelectPlan::CmpImm { x, .. }) => {
                use_reg(a);
                use_reg(b);
                use_reg(x);
            }
            None => {
                use_reg(a);
                use_reg(b);
                use_reg(cond);
            }
        },
        Op::Rotate { a, b, .. } => {
            use_reg(a);
            if shift_const(f, node.ty, b, false).is_none() {
                use_reg(b);
            }
        }
        Op::Float { op: FloatOp::Floor | FloatOp::Ceil | FloatOp::Trunc | FloatOp::Round, a } => {
            uses[a.0 as usize] += 1;
            if node.ty == Ty::F32 {
                need[a.0 as usize] = true;
            }
        }
        _ => node.op.operands(&f.pool, |u| use_reg(u)),
    }
}

fn ensure_vreg(is: &mut Isel, f: &Func, v: Value) -> u32 {
    if is.vreg_of[v.0 as usize] == NONE {
        let r = is.vregs.len() as u32;
        let c = const_of(f, v);
        is.vregs.push(Vreg {
            con: c.unwrap_or(Con::Num(0)),
            is_const: c.is_some(),
            float: f.ty(v).is_float(),
            wide: f.ty(v).size() == 16,
        });
        is.vectors |= f.ty(v).size() == 16;
        is.vreg_of[v.0 as usize] = r;
    }
    is.vreg_of[v.0 as usize]
}

struct XSel<'a> {
    is: &'a mut Isel,
    f: &'a Func,
    uses: &'a [u32],
    need_vreg: &'a [bool],
    fused_dead: &'a [bool],
    branch_plan: &'a [Option<BranchPlan>],
    select_plan: &'a [Option<SelectPlan>],
    addr_plan: &'a [Option<AddrPlan>],
    lea_plan: &'a [Option<LeaPlan>],
    pkt_plan: &'a [Option<PktPlan>],
    /// Loads that the only user does itself.
    folded: &'a [bool],
    sums_plan: &'a [Option<Value>],
    /// Values of 8 and 16 bits with garbage above them in their register.
    dirty: &'a [bool],
}

impl<'a> XSel<'a> {
    fn new_temp(&mut self, float: bool) -> u32 {
        let r = self.is.vregs.len() as u32;
        self.is.vregs.push(Vreg { con: Con::Num(0), is_const: false, float, wide: false });
        r
    }

    fn vreg(&mut self, v: Value) -> u32 {
        ensure_vreg(self.is, self.f, v)
    }

    fn arg(&mut self, v: Value) -> Arg {
        if let Some(c) = const_of(self.f, v) {
            if let Con::Slot(s, _) = c {
                self.is.slot_used[s as usize] = true;
            }
            Arg { v: NONE, float: self.f.ty(v).is_float(), c }
        } else {
            let r = self.vreg(v);
            Arg { v: r, float: self.f.ty(v).is_float(), c: Con::Num(0) }
        }
    }

    fn push_xop(&mut self, op: XOp, d: u32, a: u32, b: u32, c: u32, fl: u8, clobber: u32) {
        let idx = self.is.x64_ops.len() as u32;
        self.is.x64_ops.push(op);
        let inst_idx = self.is.code.len() as u32;
        self.is.code.push(Mi { k: K::Op, fl, enc: idx, d, a, b, c, n: 0 });
        if clobber != 0 {
            self.is.clobbers.push((inst_idx, clobber));
        }
    }

    /// The memory operand that takes the place of the load `v`, and its two registers.
    fn mem_at(&mut self, v: Value) -> (MemAt, u32, u32) {
        match self.addr_plan[v.0 as usize].unwrap() {
            AddrPlan::Slot { slot, disp } => {
                self.is.slot_used[slot as usize] = true;
                (MemAt { slot, scale: 0, off: disp }, NONE, NONE)
            }
            AddrPlan::SlotIdx { slot, idx, scale, disp } => {
                self.is.slot_used[slot as usize] = true;
                (MemAt { slot, scale, off: disp }, NONE, self.vreg(idx))
            }
            AddrPlan::Base { base, disp } => (MemAt { slot: NONE, scale: 0, off: disp }, self.vreg(base), NONE),
            AddrPlan::BaseIdx { base, idx, scale, disp } => {
                (MemAt { slot: NONE, scale, off: disp }, self.vreg(base), self.vreg(idx))
            }
        }
    }

    fn push_branch(&mut self, op: XOp, a: u32, b: u32, c: u32) {
        let enc = self.is.x64_ops.len() as u32;
        self.is.x64_ops.push(op);
        self.is.code.push(Mi { k: K::Branch, fl: 0, enc, d: NONE, a, b, c, n: 0 });
    }

    fn push_trap(&mut self, kind: u32, loc: Loc) -> u32 {
        let n = self.is.traps.len() as u32;
        self.is.traps.push(Trap { kind, loc, args: [Arg { v: NONE, float: false, c: Con::Num(0) }; 2] });
        n
    }

    fn push_call(&mut self, d: u32, target: Option<Target>, args: &[Arg], more: u32) {
        let at = self.is.pool.len() as u32;
        self.is.pool.extend_from_slice(args);
        let n = self.is.calls.len() as u32;
        self.is.calls.push(Call { target, at, len: args.len() as u32, more });
        self.is.code.push(Mi { k: K::Call, fl: 0, enc: 0, d, a: NONE, b: NONE, c: NONE, n });
    }

    /// For commutative two-address ops, put the single-use operand in `a` so `TIED` coalesces it.
    fn order_comm(&self, a: Value, b: Value) -> (Value, Value) {
        if self.uses[a.0 as usize] > 1 && self.uses[b.0 as usize] == 1 {
            (b, a)
        } else {
            (a, b)
        }
    }

    fn emit_block(&mut self, cfg: &Cfg, b: u32) {
        let x = cfg.blocks[b as usize];
        let start = self.is.code.len() as u32;

        if (b as usize) < self.f.blocks.len() {
            let nodes = &self.f.blocks[b as usize].nodes;
            let mut idx = 0usize;
            while idx < nodes.len() {
                let v = nodes[idx];
                if self.fused_dead[v.0 as usize] {
                    idx += 1;
                    continue;
                }
                if self.starts_print_batch(v) {
                    idx = self.emit_print_batch(nodes, idx);
                    continue;
                }
                self.emit_node(v);
                idx += 1;
            }
        }

        // Edge moves to successors.
        for k in 0..cfg.succs(b).len() {
            let from = self.is.edge_moves.len() as u32;
            let args = cfg.args(self.f, b, k);
            for (i, &a) in args.iter().enumerate() {
                let p = self.f.blocks[x.succ[k] as usize].params[i];
                if self.uses[p.0 as usize] == 0 {
                    continue;
                }
                let pv = self.vreg(p);
                let av = self.arg(a);
                self.is.edge_moves.push((pv, av));
            }
            self.is.edges[b as usize][k] = Span { start: from, end: self.is.edge_moves.len() as u32 };
        }

        // Terminator.
        match x.end {
            End::Jump => {
                self.is.code.push(Mi { k: K::Jump, d: NONE, a: NONE, b: NONE, c: NONE, ..Mi::default() });
            }
            End::Branch => match self.branch_plan[b as usize] {
                Some(BranchPlan::Cmp { a, b: cb, op, ty }) if self.folded[cb.0 as usize] => {
                    let ra = self.vreg(a);
                    let (at, mb, mc) = self.mem_at(cb);
                    self.push_branch(XOp::BranchCmpMem { op, ty, at }, ra, mb, mc);
                }
                Some(BranchPlan::CmpImm { a, op, ty, imm }) if self.folded[a.0 as usize] => {
                    let (at, mb, mc) = self.mem_at(a);
                    self.push_branch(XOp::BranchCmpMemImm { op, ty, imm, at }, NONE, mb, mc);
                }
                Some(BranchPlan::FpCmp { a, b: cb, op, single }) if self.folded[cb.0 as usize] => {
                    let ra = self.vreg(a);
                    let (at, mb, mc) = self.mem_at(cb);
                    self.push_branch(XOp::BranchFpCmpMem { op, single, at }, ra, mb, mc);
                }
                Some(BranchPlan::Cmp { a, b: cb, op, ty }) => {
                    let ra = self.vreg(a);
                    let rb = self.vreg(cb);
                    let enc = self.is.x64_ops.len() as u32;
                    self.is.x64_ops.push(XOp::BranchCmp { op, ty });
                    self.is.code.push(Mi { k: K::Branch, fl: 0, enc, d: NONE, a: ra, b: rb, c: NONE, n: 0 });
                }
                Some(BranchPlan::CmpImm { a, op, ty, imm }) => {
                    let ra = self.vreg(a);
                    let enc = self.is.x64_ops.len() as u32;
                    self.is.x64_ops.push(XOp::BranchCmpImm { op, ty, imm });
                    self.is.code.push(Mi { k: K::Branch, fl: 0, enc, d: NONE, a: ra, b: NONE, c: NONE, n: 0 });
                }
                Some(BranchPlan::Test { a, ty, imm, invert }) => {
                    let ra = self.vreg(a);
                    let enc = self.is.x64_ops.len() as u32;
                    self.is.x64_ops.push(XOp::BranchTest { ty, imm, invert });
                    self.is.code.push(Mi { k: K::Branch, fl: 0, enc, d: NONE, a: ra, b: NONE, c: NONE, n: 0 });
                }
                Some(BranchPlan::And { a, b: cb, invert }) => {
                    let ra = self.vreg(a);
                    let rb = self.vreg(cb);
                    let enc = self.is.x64_ops.len() as u32;
                    self.is.x64_ops.push(XOp::BranchAnd { invert });
                    self.is.code.push(Mi { k: K::Branch, fl: 0, enc, d: NONE, a: ra, b: rb, c: NONE, n: 0 });
                }
                Some(BranchPlan::FpCmp { a, b: cb, op, single }) => {
                    let xa = self.vreg(a);
                    let xb = self.vreg(cb);
                    let enc = self.is.x64_ops.len() as u32;
                    self.is.x64_ops.push(XOp::BranchFpCmp { op, single });
                    self.is.code.push(Mi { k: K::Branch, fl: 0, enc, d: NONE, a: xa, b: xb, c: NONE, n: 0 });
                }
                None => {
                    let Term::Branch { cond, .. } = self.f.blocks[b as usize].term else { unreachable!() };
                    // The normal edge is unconditional. The exceptional one
                    // remains in the CFG so its values stay live at the call.
                    let cv = if matches!(self.f.node(cond).op, Op::CallC { f: CFn::Landing, .. }) { NONE } else { self.vreg(cond) };
                    self.is.code.push(Mi { k: K::Branch, fl: 0, enc: NONE, d: NONE, a: cv, b: NONE, c: NONE, n: 0 });
                }
            },
            End::Ret => {
                let v = returned(self.f, cfg, b);
                let n = if v == NONE {
                    NONE
                } else {
                    let a = self.arg(Value(v));
                    let at = self.is.pool.len() as u32;
                    self.is.pool.push(a);
                    at
                };
                self.is.code.push(Mi { k: K::Ret, fl: 0, enc: 0, d: NONE, a: NONE, b: NONE, c: NONE, n });
            }
            End::Panic => {
                let Term::Panic { msg, loc } = self.f.blocks[b as usize].term else { unreachable!() };
                let n = self.push_trap(msg, loc);
                self.is.code.push(Mi { k: K::Panic, fl: 0, enc: 0, d: NONE, a: NONE, b: NONE, c: NONE, n });
            }
            End::Brk => {
                self.is.code.push(Mi { k: K::Brk, d: NONE, a: NONE, b: NONE, c: NONE, ..Mi::default() });
            }
        }

        self.is.spans[b as usize] = Span { start, end: self.is.code.len() as u32 };
    }

    fn starts_print_batch(&self, v: Value) -> bool {
        match self.f.node(v).op {
            Op::PrintStr(_) | Op::PrintFixed { .. } => true,
            Op::PrintVal(a) => !self.f.ty(a).is_float(),
            _ => false,
        }
    }

    fn emit_print_batch(&mut self, nodes: &[Value], start: usize) -> usize {
        let mut fmt = Vec::new();
        let mut nan = Vec::new();
        let mut tys = Vec::new();
        let pool_at = self.is.pool.len() as u32;
        let mut i = start;
        while i < nodes.len() {
            let v = nodes[i];
            match self.f.node(v).op {
                Op::PrintStr(s) => {
                    let text = &self.f.strs[s as usize];
                    format_text(&mut fmt, text);
                    format_text(&mut nan, text);
                    i += 1;
                }
                Op::PrintVal(a) if !self.f.ty(a).is_float() => {
                    if tys.len() >= MAX_PRINT_ARGS {
                        break;
                    }
                    let ty = self.f.ty(a);
                    if let Op::Const(bits) = self.f.node(a).op {
                        format_const(&mut fmt, ty, bits);
                        format_const(&mut nan, ty, bits);
                    } else {
                        let r = self.vreg(a);
                        self.is.pool.push(Arg { v: r, float: false, c: Con::Num(0) });
                        tys.push(ty);
                        let spec = format_spec(ty).as_bytes();
                        fmt.extend_from_slice(spec);
                        nan.extend_from_slice(spec);
                    }
                    i += 1;
                }
                Op::PrintFixed { a, digits } => {
                    if !tys.is_empty() {
                        break;
                    }
                    let r = self.vreg(a);
                    self.is.pool.push(Arg { v: r, float: true, c: Con::Num(0) });
                    tys.push(Ty::F64);
                    write!(fmt, "%.{digits}f").unwrap();
                    nan.extend_from_slice(b"NaN");
                    i += 1;
                    break;
                }
                _ => break,
            }
        }
        let n = self.is.prints.len() as u32;
        self.is.prints.push(Print { fmt, nan, at: pool_at, tys });
        self.is.code.push(Mi { k: K::Print, fl: 0, enc: 0, d: NONE, a: NONE, b: NONE, c: NONE, n });
        i
    }

    fn emit_sums(&mut self, v: Value, first: Value) {
        self.is.expressions = true;
        let Op::Packet { a, b, .. } = self.f.node(first).op else { unreachable!() };
        let b = b.map_or(NONE, |u| self.vreg(u));
        let (at, a, c) = match self.pkt_plan[first.0 as usize] {
            Some(PktPlan::PktSlotIdx { slot, idx, scale, disp }) => {
                self.is.slot_used[slot as usize] = true;
                (PacketAddr::PktSlotIdx { slot, scale, disp }, self.vreg(idx), NONE)
            }
            Some(PktPlan::PktBaseIdx { base, idx, scale, disp }) => {
                (PacketAddr::PktBaseIdx { scale, disp }, self.vreg(base), self.vreg(idx))
            }
            None => (PacketAddr::Plain, self.vreg(a), NONE),
            _ => unreachable!(),
        };
        let d = self.vreg(v);
        let enc = self.is.x64_ops.len() as u32;
        self.is.x64_ops.push(XOp::Sums(at));
        self.is.code.push(Mi { k: K::Packet, fl: 0, enc, d, a, b, c, n: first.0 });
    }

    fn emit_node(&mut self, v: Value) {
        let node = *self.f.node(v);
        let ty = node.ty;
        if self.folded[v.0 as usize] || (self.uses[v.0 as usize] == 0 && !node.op.has_effect(ty)) {
            return;
        }
        if let Some(first) = self.sums_plan[v.0 as usize] {
            self.emit_sums(v, first);
            return;
        }
        match self.lea_plan[v.0 as usize] {
            Some(LeaPlan::BaseIdx { base, idx, scale }) => {
                let d = self.vreg(v);
                let ra = self.vreg(base);
                let rb = self.vreg(idx);
                self.push_xop(XOp::LeaIdx { scale, off: 0 }, d, ra, rb, NONE, 0, 0);
                return;
            }
            Some(LeaPlan::SlotIdx { slot, idx, scale }) => {
                self.is.slot_used[slot as usize] = true;
                let d = self.vreg(v);
                let ra = self.vreg(idx);
                self.push_xop(XOp::LeaSlotIdx { slot, scale, off: 0 }, d, ra, NONE, NONE, 0, 0);
                return;
            }
            None => {}
        }
        match node.op {
            Op::Param => {}
            Op::Const(_) | Op::SlotAddr(_) | Op::StrAddr(_) | Op::TableAddr(_) | Op::FnAddr(_) => {
                if let Op::SlotAddr(s) = node.op {
                    self.is.slot_used[s.0 as usize] = true;
                }
                if self.need_vreg[v.0 as usize] {
                    let d = self.vreg(v);
                    self.is.code.push(Mi { k: K::Const, fl: 0, enc: 0, d, a: NONE, b: NONE, c: NONE, n: 0 });
                }
            }
            Op::Bin { op, a, b, trap, loc } if self.folded[a.0 as usize] || self.folded[b.0 as usize] => {
                let d = if self.uses[v.0 as usize] > 0 { self.vreg(v) } else { NONE };
                let (a, load) = if self.folded[b.0 as usize] { (a, b) } else { (b, a) };
                let ra = self.vreg(a);
                let (at, mb, mc) = self.mem_at(load);
                let xop = if ty.is_float() {
                    XOp::FpBinMem { op, single: ty == Ty::F32, at }
                } else {
                    let kind = match op {
                        BinOp::Sub => T_SUB,
                        BinOp::Mul => T_MUL,
                        _ => T_ADD,
                    };
                    let trap = trap.then(|| self.push_trap(kind, loc));
                    XOp::BinMem { op, ty, at, trap }
                };
                self.push_xop(xop, d, ra, mb, mc, TIED, 0);
            }
            Op::Bin { op, a, b, trap, loc } => {
                let d = if self.uses[v.0 as usize] > 0 { self.vreg(v) } else { NONE };
                // With garbage above the result, 32 bits are as good, and need nothing after them.
                let whole = if self.dirty[v.0 as usize] && ty != Ty::Bool { Ty::I32 } else { ty };
                if ty.is_float() {
                    let single = ty == Ty::F32;
                    if op == BinOp::Rem {
                        if single {
                            let fa = self.vreg(a);
                            let fb = self.vreg(b);
                            let wa = self.new_temp(true);
                            let wb = self.new_temp(true);
                            self.push_xop(XOp::Cast { from: Ty::F32, to: Ty::F64 }, wa, fa, NONE, NONE, 0, 0);
                            self.push_xop(XOp::Cast { from: Ty::F32, to: Ty::F64 }, wb, fb, NONE, NONE, 0, 0);
                            let wr = self.new_temp(true);
                            self.push_call(
                                wr,
                                Some(Target::Import(Import::Fmod)),
                                &[Arg { v: wa, float: true, c: Con::Num(0) }, Arg { v: wb, float: true, c: Con::Num(0) }],
                                0,
                            );
                            if d != NONE {
                                self.push_xop(XOp::Cast { from: Ty::F64, to: Ty::F32 }, d, wr, NONE, NONE, 0, 0);
                            }
                        } else {
                            let aa = self.arg(a);
                            let ab = self.arg(b);
                            self.push_call(d, Some(Target::Import(Import::Fmod)), &[aa, ab], 0);
                        }
                        return;
                    }
                    let (a, b) = if matches!(op, BinOp::Add | BinOp::Mul) {
                        self.order_comm(a, b)
                    } else {
                        (a, b)
                    };
                    let ra = self.vreg(a);
                    let rb = self.vreg(b);
                    let x = if ty.is_vector() { XOp::VecBin { op, ty } } else { XOp::FpBin { op, single } };
                    self.push_xop(x, d, ra, rb, NONE, TIED, 0);
                    return;
                }
                match op {
                    BinOp::Add | BinOp::And | BinOp::Or | BinOp::Xor => {
                        let trap_idx = if trap { Some(self.push_trap(T_ADD, loc)) } else { None };
                        if let Some(imm) = int_bin_imm32(self.f, op, ty, b, trap) {
                            let ra = self.vreg(a);
                            self.push_xop(XOp::IntBinImm { op, ty: whole, imm, trap: trap_idx }, d, ra, NONE, NONE, TIED, 0);
                        } else if let Some(imm) = int_bin_imm32(self.f, op, ty, a, trap) {
                            let rb = self.vreg(b);
                            self.push_xop(XOp::IntBinImm { op, ty: whole, imm, trap: trap_idx }, d, rb, NONE, NONE, TIED, 0);
                        } else {
                            let (a, b) = self.order_comm(a, b);
                            let ra = self.vreg(a);
                            let rb = self.vreg(b);
                            self.push_xop(XOp::IntBin { op, ty: whole, trap: trap_idx }, d, ra, rb, NONE, TIED, 0);
                        }
                    }
                    BinOp::Sub => {
                        let ra = self.vreg(a);
                        let trap_idx = if trap { Some(self.push_trap(T_SUB, loc)) } else { None };
                        if let Some(imm) = int_bin_imm32(self.f, op, ty, b, trap) {
                            self.push_xop(XOp::IntBinImm { op, ty: whole, imm, trap: trap_idx }, d, ra, NONE, NONE, TIED, 0);
                        } else {
                            let rb = self.vreg(b);
                            self.push_xop(XOp::IntBin { op, ty: whole, trap: trap_idx }, d, ra, rb, NONE, TIED, 0);
                        }
                    }
                    BinOp::Mul => {
                        let trap_idx = if trap { Some(self.push_trap(T_MUL, loc)) } else { None };
                        if let Some(imm) = mul_imm32(self.f, ty, b, trap) {
                            let ra = self.vreg(a);
                            self.push_xop(XOp::MulImm { ty, imm, trap: trap_idx }, d, ra, NONE, NONE, 0, 0);
                        } else if let Some(imm) = mul_imm32(self.f, ty, a, trap) {
                            let rb = self.vreg(b);
                            self.push_xop(XOp::MulImm { ty, imm, trap: trap_idx }, d, rb, NONE, NONE, 0, 0);
                        } else {
                            let (a, b) = self.order_comm(a, b);
                            let ra = self.vreg(a);
                            let rb = self.vreg(b);
                            let needs_rax_rdx = whole.bits() < 32 || (trap && !ty.is_signed());
                            let (fl, clobber) = if needs_rax_rdx { (CLOBBERS, CLOBBER_RAX_RDX) } else { (TIED, 0) };
                            self.push_xop(XOp::Mul { ty: whole, trap: trap_idx }, d, ra, rb, NONE, fl, clobber);
                        }
                    }
                    BinOp::Div | BinOp::Rem => {
                        let ra = self.vreg(a);
                        let rb = self.vreg(b);
                        let is_rem = op == BinOp::Rem;
                        let z = self.push_trap(if is_rem { T_REM_ZERO } else { T_DIV_ZERO }, loc);
                        let o = self.push_trap(if is_rem { T_REM } else { T_DIV }, loc);
                        self.push_xop(
                            XOp::DivRem { is_rem, ty, traps: Some((z, o)) },
                            d,
                            ra,
                            rb,
                            NONE,
                            CLOBBERS,
                            CLOBBER_RAX_RDX,
                        );
                    }
                    BinOp::Shl | BinOp::Shr => {
                        let ra = self.vreg(a);
                        if let Some(count) = shift_const(self.f, ty, b, trap) {
                            self.push_xop(XOp::ShiftImm { op, ty: whole, count }, d, ra, NONE, NONE, TIED, 0);
                        } else {
                            let rb = self.vreg(b);
                            let trap_idx = if trap {
                                Some(self.push_trap(if op == BinOp::Shl { T_SHL } else { T_SHR }, loc))
                            } else {
                                None
                            };
                            self.push_xop(
                                XOp::ShiftVar { op, ty, trap: trap_idx },
                                d,
                                ra,
                                rb,
                                NONE,
                                CLOBBERS | TIED,
                                CLOBBER_RCX,
                            );
                        }
                    }
                }
            }
            Op::DivUnchecked { a, b } | Op::RemUnchecked { a, b } => {
                let is_rem = matches!(node.op, Op::RemUnchecked { .. });
                let d = self.vreg(v);
                let ra = self.vreg(a);
                let rb = self.vreg(b);
                self.push_xop(XOp::DivRem { is_rem, ty, traps: None }, d, ra, rb, NONE, CLOBBERS, CLOBBER_RAX_RDX);
            }
            Op::MulHi { a, b } => {
                let d = self.vreg(v);
                let ra = self.vreg(a);
                let rb = self.vreg(b);
                self.push_xop(XOp::MulHi { ty }, d, ra, rb, NONE, CLOBBERS, CLOBBER_RAX_RDX);
            }
            Op::Cmp { op, a, b } => {
                let d = self.vreg(v);
                let cmp_ty = self.f.ty(a);
                if cmp_ty.is_float() {
                    let ra = self.vreg(a);
                    let rb = self.vreg(b);
                    self.push_xop(XOp::FpCmp { op, single: cmp_ty == Ty::F32 }, d, ra, rb, NONE, 0, 0);
                } else if let Some((op, ty, imm)) = cmp_imm_plan(self.f, op, cmp_ty, b) {
                    let ra = self.vreg(a);
                    self.push_xop(XOp::IntCmpImm { op, ty, imm }, d, ra, NONE, NONE, 0, 0);
                } else if let Some((op, ty, imm)) = cmp_imm_plan(self.f, flip_cmp(op), cmp_ty, a) {
                    let rb = self.vreg(b);
                    self.push_xop(XOp::IntCmpImm { op, ty, imm }, d, rb, NONE, NONE, 0, 0);
                } else {
                    let ra = self.vreg(a);
                    let rb = self.vreg(b);
                    self.push_xop(XOp::IntCmp { op, ty: cmp_ty }, d, ra, rb, NONE, 0, 0);
                }
                if !cmp_ty.is_float() {
                    self.is.code.last_mut().unwrap().n = self.dirty[v.0 as usize] as u32;
                }
            }
            Op::Not(a) => {
                let d = self.vreg(v);
                let ra = self.vreg(a);
                self.push_xop(XOp::Not { ty }, d, ra, NONE, NONE, TIED, 0);
            }
            Op::Neg { a, .. } if ty.is_vector() => {
                let d = self.vreg(v);
                let ra = self.vreg(a);
                self.push_xop(XOp::VecNeg { ty }, d, ra, NONE, NONE, TIED, 0);
            }
            Op::Float { a, .. } if ty.is_vector() => {
                let d = self.vreg(v);
                let ra = self.vreg(a);
                self.push_xop(XOp::VecSqrt { ty }, d, ra, NONE, NONE, TIED, 0);
            }
            Op::Join { a, b } => {
                let d = self.vreg(v);
                let ra = self.vreg(a);
                if self.folded[b.0 as usize] {
                    let (at, mb, mc) = self.mem_at(b);
                    self.push_xop(XOp::JoinMem { at }, d, ra, mb, mc, TIED, 0);
                    return;
                }
                let rb = self.vreg(b);
                self.push_xop(XOp::Join { ty }, d, ra, rb, NONE, TIED, 0);
            }
            Op::Half { a, high } => {
                let d = self.vreg(v);
                let ra = self.vreg(a);
                self.push_xop(XOp::Half { ty, high }, d, ra, NONE, NONE, TIED, 0);
            }
            Op::Neg { a, trap, loc } => {
                let d = if self.uses[v.0 as usize] > 0 { self.vreg(v) } else { NONE };
                let ra = self.vreg(a);
                let trap_idx = if trap && !ty.is_float() { Some(self.push_trap(T_NEG, loc)) } else { None };
                self.push_xop(XOp::Neg { ty, trap: trap_idx }, d, ra, NONE, NONE, TIED, 0);
            }
            // The same register, unless a block that stands before this one has asked for its own.
            Op::Cast(a) if self.is.vreg_of[v.0 as usize] == NONE && same_register(self.f, v, a, self.dirty) => {
                self.is.vreg_of[v.0 as usize] = self.vreg(a);
            }
            Op::Cast(a) => {
                let d = self.vreg(v);
                let ra = self.vreg(a);
                let from = self.f.ty(a);
                self.push_xop(XOp::Cast { from, to: ty }, d, ra, NONE, NONE, 0, 0);
                // The operand has to be extended first.
                self.is.code.last_mut().unwrap().n = self.dirty[a.0 as usize] as u32;
            }
            Op::Bits(a) => {
                let d = self.vreg(v);
                let ra = self.vreg(a);
                self.push_xop(XOp::Bits { to_float: ty.is_float(), wide: ty.size() == 8 }, d, ra, NONE, NONE, 0, 0);
            }
            Op::Select { cond, a, b } => {
                let d = self.vreg(v);
                let ra = self.vreg(a);
                let rb = self.vreg(b);
                match self.select_plan[v.0 as usize] {
                    Some(SelectPlan::Cmp { op, cmp_ty }) => {
                        self.push_xop(XOp::SelectCmp { op, cmp_ty }, d, ra, rb, NONE, TIED, 0);
                    }
                    Some(SelectPlan::CmpImm { op, cmp_ty, imm, x }) => {
                        let rx = self.vreg(x);
                        self.push_xop(XOp::SelectCmpImm { op, cmp_ty, imm }, d, ra, rb, rx, TIED, 0);
                    }
                    None => {
                        let rc = self.vreg(cond);
                        let fl = if ty.is_float() { 0 } else { TIED };
                        self.push_xop(XOp::Select { ty }, d, ra, rb, rc, fl, 0);
                    }
                }
            }
            Op::Float { op, a } => {
                let d = if self.uses[v.0 as usize] > 0 { self.vreg(v) } else { NONE };
                let single = ty == Ty::F32;
                match op {
                    FloatOp::Sqrt | FloatOp::Abs => {
                        let ra = self.vreg(a);
                        self.push_xop(XOp::FloatUnary { op, single }, d, ra, NONE, NONE, TIED, 0);
                    }
                    FloatOp::Floor | FloatOp::Ceil | FloatOp::Trunc | FloatOp::Round => {
                        let imp = match op {
                            FloatOp::Floor => Import::Floor,
                            FloatOp::Ceil => Import::Ceil,
                            FloatOp::Trunc => Import::Trunc,
                            FloatOp::Round => Import::Round,
                            _ => unreachable!(),
                        };
                        if single {
                            let ra = self.vreg(a);
                            let wa = self.new_temp(true);
                            self.push_xop(XOp::Cast { from: Ty::F32, to: Ty::F64 }, wa, ra, NONE, NONE, 0, 0);
                            let wr = self.new_temp(true);
                            self.push_call(wr, Some(Target::Import(imp)), &[Arg { v: wa, float: true, c: Con::Num(0) }], 0);
                            if d != NONE {
                                self.push_xop(XOp::Cast { from: Ty::F64, to: Ty::F32 }, d, wr, NONE, NONE, 0, 0);
                            }
                        } else {
                            let aa = self.arg(a);
                            self.push_call(d, Some(Target::Import(imp)), &[aa], 0);
                        }
                    }
                }
            }
            Op::Fma { a, b, c } => {
                let d = if self.uses[v.0 as usize] > 0 { self.vreg(v) } else { NONE };
                let imp = if ty == Ty::F32 { Import::FmaF } else { Import::C(CFn::Fma) };
                let aa = self.arg(a);
                let ab = self.arg(b);
                let ac = self.arg(c);
                self.push_call(d, Some(Target::Import(imp)), &[aa, ab, ac], 0);
            }
            Op::Bit { op, a } => {
                let d = self.vreg(v);
                let ra = self.vreg(a);
                let src_ty = self.f.ty(a);
                let clobber = match op {
                    BitOp::CountOnes | BitOp::ReverseBits => CLOBBER_RAX,
                    _ => 0,
                };
                let fl = if clobber != 0 { CLOBBERS } else { 0 };
                self.push_xop(XOp::Bit { op, ty: src_ty }, d, ra, NONE, NONE, fl, clobber);
            }
            Op::Rotate { left, a, b } => {
                let d = self.vreg(v);
                let ra = self.vreg(a);
                if let Some(count) = shift_const(self.f, ty, b, false) {
                    self.push_xop(XOp::RotateImm { left, ty, count }, d, ra, NONE, NONE, TIED, 0);
                } else {
                    let rb = self.vreg(b);
                    self.push_xop(XOp::RotateVar { left, ty }, d, ra, rb, NONE, CLOBBERS | TIED, CLOBBER_RCX);
                }
            }
            Op::Call { callee, args, caller } => {
                let d = if ty != Ty::Unit && self.uses[v.0 as usize] > 0 { self.vreg(v) } else { NONE };
                let list: Vec<Arg> = self.f.args(args).iter().map(|&u| self.arg(u)).collect();
                let more = if caller.pos != Pos::default() && caller.pos != Pos::LIBRARY { v.0 + 1 } else { 0 };
                self.push_call(d, Some(Target::Func(callee)), &list, more);
            }
            Op::CallAt { args } => {
                let d = if ty != Ty::Unit && self.uses[v.0 as usize] > 0 { self.vreg(v) } else { NONE };
                let list: Vec<Arg> = self.f.args(args).iter().map(|&u| self.arg(u)).collect();
                self.push_call(d, None, &list, 0);
            }
            Op::CallC { f: CFn::Landing, .. } => {}
            Op::CallC { f: cfn, args } => {
                let d = if ty != Ty::Unit && self.uses[v.0 as usize] > 0 { self.vreg(v) } else { NONE };
                let list: Vec<Arg> = self.f.args(args).iter().map(|&u| self.arg(u)).collect();
                let target = match cfn {
                    CFn::Malloc | CFn::Realloc | CFn::Free if pon_ir::threads() => Target::Import(Import::C(cfn)),
                    CFn::Malloc => Target::Runtime(Runtime::Malloc),
                    CFn::Realloc => Target::Runtime(Runtime::Realloc),
                    CFn::Free => Target::Runtime(Runtime::Free),
                    CFn::Abort => Target::Runtime(Runtime::Abort),
                    CFn::Attempt => Target::Runtime(Runtime::Attempt),
                    CFn::Exit if pon_ir::threads() => Target::Runtime(Runtime::End),
                    CFn::Block => Target::Runtime(Runtime::Block),
                    c => Target::Import(Import::C(c)),
                };
                self.push_call(d, Some(target), &list, 0);
            }
            Op::Atomic { op, args, .. } => {
                let d = if ty != Ty::Unit && self.uses[v.0 as usize] > 0 { self.vreg(v) } else { NONE };
                let list: Vec<Arg> = self.f.args(args)[..op.inputs()].iter().map(|&u| self.arg(u)).collect();
                self.push_call(d, None, &list, v.0 + 1);
            }
            Op::Load { .. } => {
                let d = self.vreg(v);
                match self.addr_plan[v.0 as usize].unwrap() {
                    AddrPlan::Slot { slot, disp } => {
                        self.is.slot_used[slot as usize] = true;
                        let n = self.is.places.len() as u32;
                        self.is.places.push(Place { slot, off: disp as i64 });
                        self.is.code.push(Mi { k: K::Slot, fl: 0, enc: ty as u32, d, a: NONE, b: NONE, c: NONE, n });
                    }
                    AddrPlan::SlotIdx { slot, idx, scale, disp } => {
                        self.is.slot_used[slot as usize] = true;
                        let ri = self.vreg(idx);
                        self.push_xop(XOp::LoadSlotIdx { ty, slot, scale, off: disp }, d, ri, NONE, NONE, 0, 0);
                    }
                    AddrPlan::Base { base, disp } => {
                        let ra = self.vreg(base);
                        self.push_xop(XOp::Load { ty, off: disp }, d, ra, NONE, NONE, 0, 0);
                    }
                    AddrPlan::BaseIdx { base, idx, scale, disp } => {
                        let ra = self.vreg(base);
                        let rb = self.vreg(idx);
                        self.push_xop(XOp::LoadIdx { ty, scale, off: disp }, d, ra, rb, NONE, 0, 0);
                    }
                }
            }
            Op::Store { a, .. } => {
                let val_ty = self.f.ty(a);
                let plan = self.addr_plan[v.0 as usize].unwrap();
                let imm = store_imm32(self.f, val_ty, a);
                match plan {
                    AddrPlan::Slot { slot, disp } => {
                        self.is.slot_used[slot as usize] = true;
                        if let Some(imm) = imm {
                            self.push_xop(XOp::StoreSlotImm { ty: val_ty, slot, off: disp, imm }, NONE, NONE, NONE, NONE, STORES, 0);
                        } else {
                            let rc = self.vreg(a);
                            let n = self.is.places.len() as u32;
                            self.is.places.push(Place { slot, off: disp as i64 });
                            self.is.code.push(Mi { k: K::Slot, fl: STORES, enc: val_ty as u32, d: NONE, a: NONE, b: NONE, c: rc, n });
                        }
                    }
                    AddrPlan::SlotIdx { slot, idx, scale, disp } => {
                        self.is.slot_used[slot as usize] = true;
                        let ri = self.vreg(idx);
                        let rc = self.vreg(a);
                        self.push_xop(XOp::StoreSlotIdx { ty: val_ty, slot, scale, off: disp }, NONE, ri, NONE, rc, STORES, 0);
                    }
                    AddrPlan::Base { base, disp } => {
                        let ra = self.vreg(base);
                        if let Some(imm) = imm {
                            self.push_xop(XOp::StoreImm { ty: val_ty, off: disp, imm }, NONE, ra, NONE, NONE, STORES, 0);
                        } else {
                            let rc = self.vreg(a);
                            self.push_xop(XOp::Store { ty: val_ty, off: disp }, NONE, ra, NONE, rc, STORES, 0);
                        }
                    }
                    AddrPlan::BaseIdx { base, idx, scale, disp } => {
                        let ra = self.vreg(base);
                        let rb = self.vreg(idx);
                        if let Some(imm) = imm {
                            self.push_xop(XOp::StoreIdxImm { ty: val_ty, scale, off: disp, imm }, NONE, ra, rb, NONE, STORES, 0);
                        } else {
                            let rc = self.vreg(a);
                            self.push_xop(XOp::StoreIdx { ty: val_ty, scale, off: disp }, NONE, ra, rb, rc, STORES, 0);
                        }
                    }
                }
            }
            Op::Copy { to, from, size, .. } => {
                if size == 0 {
                    return;
                }
                if size > MAX_INLINE_COPY {
                    let a_to = self.arg(to);
                    let a_from = self.arg(from);
                    let a_sz = Arg { v: NONE, float: false, c: Con::Num(size as u64) };
                    self.push_call(NONE, Some(Target::Import(Import::C(CFn::Memcpy))), &[a_to, a_from, a_sz], 0);
                } else {
                    let (to_p, ra) = if let Some(s) = slot_of(self.f, to) {
                        self.is.slot_used[s as usize] = true;
                        (Place { slot: s, off: 0 }, NONE)
                    } else {
                        (Place { slot: NONE, off: 0 }, self.vreg(to))
                    };
                    let (from_p, rb) = if let Some(s) = slot_of(self.f, from) {
                        self.is.slot_used[s as usize] = true;
                        (Place { slot: s, off: 0 }, NONE)
                    } else {
                        (Place { slot: NONE, off: 0 }, self.vreg(from))
                    };
                    let n = self.is.copies.len() as u32;
                    self.is.copies.push(MiCopy { to: to_p, from: from_p, size });
                    self.is.code.push(Mi { k: K::Copy, fl: 0, enc: 0, d: NONE, a: ra, b: rb, c: NONE, n });
                }
            }
            Op::Bounds { index, len, loc } => {
                let ra = self.vreg(index);
                let n = self.is.traps.len() as u32;
                let a0 = Arg { v: ra, float: false, c: Con::Num(0) };
                if let Some(imm) = bounds_imm32(self.f, len) {
                    let a1 = Arg { v: NONE, float: false, c: Con::Num(imm as u64) };
                    self.is.traps.push(Trap { kind: T_BOUNDS, loc, args: [a0, a1] });
                    self.is.code.push(Mi { k: K::Bounds, fl: 0, enc: imm, d: NONE, a: ra, b: NONE, c: NONE, n });
                } else {
                    let rb = self.vreg(len);
                    let a1 = Arg { v: rb, float: false, c: Con::Num(0) };
                    self.is.traps.push(Trap { kind: T_BOUNDS, loc, args: [a0, a1] });
                    self.is.code.push(Mi { k: K::Bounds, fl: 0, enc: NONE, d: NONE, a: ra, b: rb, c: NONE, n });
                }
            }
            Op::PrintVal(a) => {
                debug_assert!(self.f.ty(a).is_float());
                let aa = self.arg(a);
                let rt = if self.f.ty(a) == Ty::F32 { Runtime::PrintF32 } else { Runtime::PrintF64 };
                self.push_call(NONE, Some(Target::Runtime(rt)), &[aa], 0);
            }
            Op::PrintBytes { addr, len } => {
                let a0 = self.arg(addr);
                let a1 = self.arg(len);
                self.push_call(NONE, Some(Target::Runtime(Runtime::PrintBytes)), &[a0, a1], 0);
            }
            Op::Format { a, debug, buf } => {
                let d = if self.uses[v.0 as usize] > 0 { self.vreg(v) } else { NONE };
                let src_ty = self.f.ty(a);
                let mode = format_mode(src_ty, debug);
                let a_buf = self.arg(buf);
                let a_val = self.arg(a);
                let rt = if src_ty.is_float() { Runtime::FormatF64 } else { Runtime::FormatInt };
                self.push_call(d, Some(Target::Runtime(rt)), &[a_buf, a_val], mode);
            }
            Op::FormatFixed { a, digits, buf } => {
                let d = if self.uses[v.0 as usize] > 0 { self.vreg(v) } else { NONE };
                let a_buf = self.arg(buf);
                let a_val = self.arg(a);
                self.push_call(d, Some(Target::Runtime(Runtime::FormatF64)), &[a_buf, a_val], FORMAT_FIXED + digits);
            }
            Op::PanicBytes { addr, len, loc } => {
                let n = self.push_trap(0, loc);
                let a0 = self.arg(addr);
                let a1 = self.arg(len);
                self.push_call(NONE, Some(Target::Runtime(Runtime::PanicBytes)), &[a0, a1], n);
            }
            Op::Packet { kind, a, b, .. } => {
                self.is.expressions = true;
                let d = if !kind.stores() && self.uses[v.0 as usize] > 0 { self.vreg(v) } else { NONE };
                let rb = b.map_or(NONE, |u| self.vreg(u));
                match self.pkt_plan[v.0 as usize] {
                    Some(PktPlan::PktSlotIdx { slot, idx, scale, disp }) => {
                        self.is.slot_used[slot as usize] = true;
                        let ri = self.vreg(idx);
                        let enc = self.is.x64_ops.len() as u32;
                        self.is.x64_ops.push(XOp::Packet(PacketAddr::PktSlotIdx { slot, scale, disp }));
                        self.is.code.push(Mi { k: K::Packet, fl: 0, enc, d, a: ri, b: rb, c: NONE, n: v.0 });
                    }
                    Some(PktPlan::PktBaseIdx { base, idx, scale, disp }) => {
                        let ra = self.vreg(base);
                        let rc = self.vreg(idx);
                        let enc = self.is.x64_ops.len() as u32;
                        self.is.x64_ops.push(XOp::Packet(PacketAddr::PktBaseIdx { scale, disp }));
                        self.is.code.push(Mi { k: K::Packet, fl: 0, enc, d, a: ra, b: rb, c: rc, n: v.0 });
                    }
                    None => {
                        let ra = self.vreg(a);
                        self.is.code.push(Mi { k: K::Packet, fl: 0, enc: NONE, d, a: ra, b: rb, c: NONE, n: v.0 });
                    }
                    _ => unreachable!(),
                }
            }
            Op::Vector { e, store, a, b, c, .. } => {
                self.is.expressions = true;
                let d = if !store && self.uses[v.0 as usize] > 0 { self.vreg(v) } else { NONE };
                match self.pkt_plan[v.0 as usize] {
                    Some(PktPlan::VecSlotIdx { slot_a, disp_a, slot_b, disp_b, idx, scale }) => {
                        self.is.slot_used[slot_a as usize] = true;
                        if slot_b != NONE { self.is.slot_used[slot_b as usize] = true; }
                        let ri = self.vreg(idx);
                        let rb = if e.0.contains(&pon_ssa::Lane::ScalarB) { self.vreg(b) } else { NONE };
                        let rc = if e.0.contains(&pon_ssa::Lane::ScalarC) || e.0.contains(&pon_ssa::Lane::Index) {
                            self.vreg(c)
                        } else {
                            NONE
                        };
                        let enc = self.is.x64_ops.len() as u32;
                        self.is.x64_ops.push(XOp::Packet(PacketAddr::VecSlotIdx {
                            slot_a, disp_a, slot_b, disp_b, scale,
                        }));
                        self.is.code.push(Mi { k: K::Packet, fl: 0, enc, d, a: ri, b: rb, c: rc, n: v.0 });
                    }
                    Some(PktPlan::VecBaseIdx { base_a, disp_a, base_b, disp_b, idx, scale }) => {
                        let ra = self.vreg(base_a);
                        let (rb, b_is_ptr) = if let Some(bb) = base_b {
                            (self.vreg(bb), true)
                        } else if e.0.contains(&pon_ssa::Lane::ScalarB) {
                            (self.vreg(b), false)
                        } else {
                            (NONE, false)
                        };
                        let rc = self.vreg(idx);
                        let enc = self.is.x64_ops.len() as u32;
                        self.is.x64_ops.push(XOp::Packet(PacketAddr::VecBaseIdx {
                            disp_a, disp_b, b_is_ptr, scale,
                        }));
                        self.is.code.push(Mi { k: K::Packet, fl: 0, enc, d, a: ra, b: rb, c: rc, n: v.0 });
                    }
                    None => {
                        let ra = self.vreg(a);
                        let rb = if b != a { self.vreg(b) } else { ra };
                        let rc = if c != a { self.vreg(c) } else { ra };
                        self.is.code.push(Mi { k: K::Packet, fl: 0, enc: NONE, d, a: ra, b: rb, c: rc, n: v.0 });
                    }
                    _ => unreachable!(),
                }
            }
            Op::PrintStr(_) | Op::PrintFixed { .. } => unreachable!("handled by emit_print_batch"),
        }
    }
}
