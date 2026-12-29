//! IR to x86-64 (System V AMD64 ABI) machine code in one pass (debug tier).
//!
//! Conventions match `x64::runtime` and `x64::atomic`:
//! - Integer/bool/ptr args 0..5 in `rdi, rsi, rdx, rcx, r8, r9`, args 6..7 at `[rsp + 0..16]`.
//! - Float args 0..7 in `xmm0..xmm7`.
//! - Return value in `rax` or `xmm0`.
//! - `u8`, `u16`, `u32`, `bool` are zero-extended to 64 bits (`bool` is 0 or 1).
//! - `i8`, `i16` are sign-extended to 32 bits; upper 32 bits of `i8`/`i16`/`i32` unspecified.
//! - Callee-saved registers: `rbx, rbp, r12, r13, r14, r15`.
use crate::x64::atomic;
use crate::x64::enc::*;
use crate::*;
use pon_ir::*;
use std::cell::Cell;

const INT_ARG_REGS: [u8; 6] = [RDI, RSI, RDX, RCX, R8, R9];
const CALLEE_REGS: [u8; 5] = [RBX, R12, R13, R14, R15];
const PROBE_PAGE: i32 = 4096;
const MAX_FRAME: u64 = 1 << 30;

thread_local! {
    static XGEN: Cell<Option<Box<XGen>>> = const { Cell::new(None) };
}

pub fn compile(f: &IrFn, platform: Platform) -> CompiledFn {
    let mut g = XGEN.take().unwrap_or_default();
    g.linux = platform.os() == Os::Linux;
    let out = g.run(f);
    XGEN.set(Some(g));
    CompiledFn { tables: f.tables.clone(), ..out }
}

#[derive(Clone, Copy)]
enum LocalHome {
    Reg(u8),
    Stack(i32), // negative offset from rbp
}

struct TrapStub {
    trap: u32,
    pos: Pos,
    jumps: Vec<usize>,
}

struct BoundsStub {
    pos: Pos,
    index: Value,
    len: Value,
    /// Byte offset of jump into this stub.
    jump: usize,
    /// Temporary slots holding `index` and `len` at the check point.
    index_off: i32,
    len_off: i32,
}

#[derive(Default)]
struct XGen {
    linux: bool,
    code: Vec<u8>,
    relocs: Vec<Reloc>,
    strs: Vec<Vec<u8>>,
    unwind: Vec<(u32, u32)>,
    callers: Vec<Caller>,

    // Per-function layout
    local_homes: Vec<LocalHome>,
    unset_locals: Vec<usize>,
    saved_regs: Vec<u8>,
    slot_offs: Vec<i32>,  // negative offset from rbp for each IrFn::slots[s]
    val_slot: Vec<i32>,   // negative offset from rbp for each Value in the function (reused per block)
    last_use: Vec<u32>,
    free_temps: Vec<i32>,
    next_temp_off: i32,   // grows more negative as temp slots are allocated
    min_temp_off: i32,
    out_arg_space: i32,   // outgoing stack args space (multiple of 16)

    // Branches & labels
    block_off: Vec<usize>,
    block_fixups: Vec<(usize, BlockId)>,
    ret_jumps: Vec<usize>,
    trap_stubs: Vec<TrapStub>,
    bounds_stubs: Vec<BoundsStub>,
    panic_jumps: Vec<usize>,
    bounds_jumps: Vec<usize>,
    panic_bytes_jumps: Vec<usize>,
    true_str: Option<u32>,
    false_str: Option<u32>,
    print_fmt: Vec<u8>,
}

impl XGen {
    fn reset(&mut self) {
        self.code.clear();
        self.relocs.clear();
        self.strs.clear();
        self.unwind.clear();
        self.callers.clear();
        self.local_homes.clear();
        self.unset_locals.clear();
        self.saved_regs.clear();
        self.slot_offs.clear();
        self.val_slot.clear();
        self.last_use.clear();
        self.free_temps.clear();
        self.block_off.clear();
        self.block_fixups.clear();
        self.ret_jumps.clear();
        self.trap_stubs.clear();
        self.bounds_stubs.clear();
        self.panic_jumps.clear();
        self.bounds_jumps.clear();
        self.panic_bytes_jumps.clear();
        self.true_str = None;
        self.false_str = None;
        self.print_fmt.clear();
    }

    fn here(&self) -> usize { self.code.len() }

    fn call(&mut self, target: Target) {
        let at = call_rel32(&mut self.code, 0);
        self.relocs.push(Reloc { at: at as u32, kind: RelocKind::Disp32, target });
    }

    fn addr(&mut self, dst: u8, target: Target) {
        lea(&mut self.code, true, dst, Mem::rip(0));
        let at = self.here() - 4;
        self.relocs.push(Reloc { at: at as u32, kind: RelocKind::RipRel32, target });
    }

    fn intern_str(&mut self, bytes: &[u8]) -> u32 {
        self.strs.push(bytes.to_vec());
        self.strs.len() as u32 - 1
    }

    fn bool_str(&mut self, val: bool) -> u32 {
        let slot = if val { &mut self.true_str } else { &mut self.false_str };
        if let Some(id) = *slot { return id; }
        let id = self.intern_str(if val { b"true" } else { b"false" });
        if val { self.true_str = Some(id); } else { self.false_str = Some(id); }
        id
    }

    fn run(&mut self, f: &IrFn) -> CompiledFn {
        self.reset();
        self.plan_layout(f);

        // Prologue: push rbp; mov rbp, rsp; save callee-saved regs; allocate frame (with stack probe if > 4 KB).
        push(&mut self.code, RBP);
        mov_rr(&mut self.code, true, RBP, RSP);
        let saved_bytes = (self.saved_regs.len() as i32) * 8;
        for &r in &self.saved_regs {
            push(&mut self.code, r);
        }

        // We patch the frame allocation after emitting all blocks (since `min_temp_off` is finalized then).
        // Reserve a fixed-size prologue slot (or emit directly if we know exact temp count!).
        // Even better: `plan_layout` ALREADY assigned `val_slot[v]` and computed exact `min_temp_off`!
        let total_below_rbp = (-self.min_temp_off).max(saved_bytes) + self.out_arg_space;
        let aligned_below_rbp = (total_below_rbp as u64).next_multiple_of(16).min(MAX_FRAME) as i32;
        let sub_rsp = aligned_below_rbp - saved_bytes;
        self.emit_stack_alloc(sub_rsp);

        // Move incoming parameters from System V registers / caller stack into their local homes,
        // then clear any non-parameter local that may be read before being set (IR contract).
        self.store_params(f);
        self.clear_unset_locals();

        // Emit all basic blocks in order.
        self.block_off.resize(f.blocks.len(), 0);
        for (bi, block) in f.blocks.iter().enumerate() {
            self.block_off[bi] = self.here();
            self.emit_block(f, bi, block);
        }

        // Epilogue (shared by all `Term::Return`).
        let epilogue_at = self.here();
        for at in std::mem::take(&mut self.ret_jumps) {
            patch_rel32(&mut self.code, at, epilogue_at);
        }
        if sub_rsp > 0 {
            alu_ri(&mut self.code, Alu::Add, true, RSP, sub_rsp);
        }
        for &r in self.saved_regs.iter().rev() {
            pop(&mut self.code, r);
        }
        pop(&mut self.code, RBP);
        ret(&mut self.code);

        // Cold trap / bounds / panic stubs.
        self.emit_stubs(f);

        // Patch all block-to-block jumps.
        for (at, target) in std::mem::take(&mut self.block_fixups) {
            let dst = self.block_off[target.0 as usize];
            patch_rel32(&mut self.code, at, dst);
        }

        CompiledFn {
            unwind: std::mem::take(&mut self.unwind),
            callers: std::mem::take(&mut self.callers),
            code: Code::X64(std::mem::take(&mut self.code)),
            relocs: std::mem::take(&mut self.relocs),
            strs: std::mem::take(&mut self.strs),
            tables: vec![],
        }
    }

    fn emit_stack_alloc(&mut self, sub_rsp: i32) {
        if sub_rsp <= 0 {
            return;
        }
        if sub_rsp <= PROBE_PAGE {
            alu_ri(&mut self.code, Alu::Sub, true, RSP, sub_rsp);
            return;
        }
        // Touch every 4 KB page top-down so stack overflow always faults on the guard page.
        mov_rr(&mut self.code, true, R11, RSP);
        alu_ri(&mut self.code, Alu::Sub, true, R11, sub_rsp);
        let probe = self.here();
        alu_ri(&mut self.code, Alu::Sub, true, RSP, PROBE_PAGE);
        alu_rr(&mut self.code, Alu::Cmp, true, RSP, R11);
        let done = jcc_rel32(&mut self.code, Cc::BE, 0);
        mov_mi8(&mut self.code, Mem::base(RSP, 0), 0);
        let back = jmp_rel32(&mut self.code, 0);
        patch_rel32(&mut self.code, back, probe);
        let done_at = self.here();
        patch_rel32(&mut self.code, done, done_at);
        mov_rr(&mut self.code, true, RSP, R11);
        mov_mi8(&mut self.code, Mem::base(RSP, 0), 0);
    }

    /// Assigns homes to locals, stack slots, and reusable block-local value temps in one linear pass.
    fn plan_layout(&mut self, f: &IrFn) {
        let n_locals = f.locals.len();
        let mut local_uses = vec![0u32; n_locals];
        let mut local_read = vec![false; n_locals];
        let mut entry_set = vec![false; n_locals];
        let mut read_before_set = vec![false; n_locals];
        let mut max_out_stack = 0i32;

        // Pass 1: map each instruction to its defining block, count local uses, track potentially
        // unset reads, compute block-local `last_use` vs cross-block `Value`s, and find outgoing stack space.
        let mut def_block = vec![u32::MAX; f.insts.len()];
        for (bi, b) in f.blocks.iter().enumerate() {
            for i in b.start..b.end {
                def_block[i as usize] = bi as u32;
            }
        }
        let mut cross_block = vec![false; f.insts.len()];
        self.last_use.resize(f.insts.len(), u32::MAX);
        for (bi, b) in f.blocks.iter().enumerate() {
            for i in b.start..b.end {
                let inst = &f.insts[i as usize];
                match inst {
                    Inst::Get(l) => {
                        let li = l.0 as usize;
                        local_uses[li] += 1;
                        local_read[li] = true;
                        if bi == 0 && !entry_set[li] {
                            read_before_set[li] = true;
                        }
                    }
                    Inst::Set(l, _) => {
                        let li = l.0 as usize;
                        local_uses[li] += 1;
                        if bi == 0 {
                            entry_set[li] = true;
                        }
                    }
                    Inst::Call { args, .. } => {
                        let int_args = args.iter().filter(|v| !self.val_ty(f, **v).is_float()).count();
                        if int_args > 6 {
                            max_out_stack = max_out_stack.max(((int_args - 6) * 8) as i32);
                        }
                    }
                    Inst::CallC { args, .. } => {
                        let int_args = args.iter().filter(|v| !self.val_ty(f, **v).is_float()).count();
                        if int_args > 6 {
                            max_out_stack = max_out_stack.max(((int_args - 6) * 8) as i32);
                        }
                    }
                    Inst::CallAt { args, .. } => {
                        let call_args = &args[..args.len() - 1];
                        let int_args = call_args.iter().filter(|v| !self.val_ty(f, **v).is_float()).count();
                        if int_args > 6 {
                            max_out_stack = max_out_stack.max(((int_args - 6) * 8) as i32);
                        }
                    }
                    Inst::PrintVal { .. } | Inst::PrintFixed { .. } => {
                        // Print batches can pass up to 8 values (+ format in rdi -> up to 3 on stack).
                        max_out_stack = max_out_stack.max(32);
                    }
                    _ => {}
                }
                visit_inst_uses(inst, |v| {
                    let idx = v.0 as usize;
                    if def_block[idx] != bi as u32 {
                        cross_block[idx] = true;
                    } else if self.last_use[idx] == u32::MAX || i > self.last_use[idx] {
                        self.last_use[idx] = i;
                    }
                });
            }
            let term_val = match &b.term {
                Term::Branch { cond, .. } => Some(*cond),
                Term::Return(Some(v)) => Some(*v),
                _ => None,
            };
            if let Some(v) = term_val {
                let idx = v.0 as usize;
                if def_block[idx] != bi as u32 {
                    cross_block[idx] = true;
                } else if self.last_use[idx] == u32::MAX || b.end > self.last_use[idx] {
                    self.last_use[idx] = b.end;
                }
            }
        }
        self.out_arg_space = (max_out_stack as usize).next_multiple_of(16) as i32;
        for l in f.param_count as usize..n_locals {
            if local_read[l] && (read_before_set[l] || !entry_set[l]) {
                self.unset_locals.push(l);
            }
        }

        // Pick up to 5 hottest non-float locals for callee-saved GPRs (rbx, r12..r15).
        let mut cand: Vec<(u32, usize)> = (0..n_locals)
            .filter(|&l| !f.locals[l].is_float() && local_uses[l] >= 2)
            .map(|l| (local_uses[l], l))
            .collect();
        cand.sort_unstable_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
        cand.truncate(CALLEE_REGS.len());

        self.local_homes.resize(n_locals, LocalHome::Stack(0));
        for (k, &(_, l)) in cand.iter().enumerate() {
            let reg = CALLEE_REGS[k];
            self.saved_regs.push(reg);
            self.local_homes[l] = LocalHome::Reg(reg);
        }

        // Frame offset cursor grows downward from `rbp`.
        let mut off = -((self.saved_regs.len() as i32) * 8);
        for l in 0..n_locals {
            if matches!(self.local_homes[l], LocalHome::Stack(_)) {
                off -= 8;
                self.local_homes[l] = LocalHome::Stack(off);
            }
        }

        // Assign aligned stack slots for `IrFn::slots` (rbp is 16-byte aligned).
        self.slot_offs.resize(f.slots.len(), 0);
        for (s, slot) in f.slots.iter().enumerate() {
            let align = (slot.align as i32).max(1);
            let size = slot.size as i32;
            off -= size;
            // Round `off` down (more negative) to a multiple of `align`.
            let rem = (-off) % align;
            if rem != 0 {
                off -= align - rem;
            }
            self.slot_offs[s] = off;
        }
        // Re-align `off` to 8 bytes for value temp slots.
        let rem8 = (-off) % 8;
        if rem8 != 0 {
            off -= 8 - rem8;
        }

        // Values live across basic blocks get permanent stack slots above the per-block scratch area.
        self.val_slot.resize(f.insts.len(), 0);
        for (idx, &cross) in cross_block.iter().enumerate() {
            if cross && self.inst_ty(f, &f.insts[idx]) != Ty::Unit {
                off -= 8;
                self.val_slot[idx] = off;
            }
        }

        // Assign reusable 8-byte temp slots to block-local Values (freed once after last_use).
        let mut freed = vec![false; f.insts.len()];
        self.next_temp_off = off;
        self.min_temp_off = off;
        for b in &f.blocks {
            self.free_temps.clear();
            let base_off = off;
            self.next_temp_off = base_off;
            for i in b.start..b.end {
                let inst = &f.insts[i as usize];
                // Release inputs AFTER assigning `i`'s output so an instruction's output slot
                // never aliases its input slot, and free each Value at most once even if `inst`
                // references the same Value multiple times.
                let produces = self.inst_ty(f, inst) != Ty::Unit;
                if produces && !cross_block[i as usize] {
                    let slot = if let Some(s) = self.free_temps.pop() {
                        s
                    } else {
                        self.next_temp_off -= 8;
                        self.min_temp_off = self.min_temp_off.min(self.next_temp_off);
                        self.next_temp_off
                    };
                    self.val_slot[i as usize] = slot;
                }
                visit_inst_uses(inst, |v| {
                    let idx = v.0 as usize;
                    if !cross_block[idx] && self.last_use[idx] == i && !freed[idx] && self.val_slot[idx] != 0 {
                        freed[idx] = true;
                        self.free_temps.push(self.val_slot[idx]);
                    }
                });
            }
        }
    }

    fn inst_ty(&self, f: &IrFn, inst: &Inst) -> Ty {
        match inst {
            Inst::Const { ty, .. } | Inst::Bin { ty, .. } | Inst::Not { ty, .. }
            | Inst::Neg { ty, .. } | Inst::Float { ty, .. } | Inst::Fma { ty, .. }
            | Inst::Rotate { ty, .. } | Inst::MulHi { ty, .. } | Inst::Load { ty, .. } => *ty,
            Inst::Checked | Inst::Cmp { .. } => Ty::Bool,
            Inst::Get(l) => f.locals[l.0 as usize],
            Inst::Cast { to, .. } => *to,
            Inst::Bit { op, ty, .. } => match op {
                BitOp::LeadingZeros | BitOp::TrailingZeros | BitOp::CountOnes => Ty::U32,
                BitOp::SwapBytes | BitOp::ReverseBits => *ty,
            },
            Inst::Call { ret, .. } | Inst::CallAt { ret, .. } => *ret,
            Inst::CallC { f: cfn, .. } => cfn.sig().1,
            Inst::Atomic { op, ty, .. } => op.ret(*ty),
            Inst::FnAddr(_) | Inst::SlotAddr(_) | Inst::StrAddr(_) | Inst::TableAddr(_)
            | Inst::Format { .. } | Inst::FormatFixed { .. } => Ty::Usize,
            Inst::Set(..) | Inst::Store { .. } | Inst::Copy { .. } | Inst::Bounds { .. }
            | Inst::PrintStr(_) | Inst::PrintVal { .. } | Inst::PrintFixed { .. }
            | Inst::PrintBytes { .. } | Inst::PanicBytes { .. } => Ty::Unit,
        }
    }

    fn val_ty(&self, f: &IrFn, v: Value) -> Ty { self.inst_ty(f, &f.insts[v.0 as usize]) }

    fn store_params(&mut self, f: &IrFn) {
        let mut ni = 0usize;
        let mut nf = 0usize;
        for p in 0..f.param_count as usize {
            let ty = f.locals[p];
            if ty.is_float() {
                let src = nf as u8;
                nf += 1;
                let LocalHome::Stack(off) = self.local_homes[p] else { unreachable!() };
                if ty == Ty::F32 {
                    movss_mr(&mut self.code, Mem::base(RBP, off), src);
                } else {
                    movsd_mr(&mut self.code, Mem::base(RBP, off), src);
                }
            } else {
                let src_reg = if ni < 6 {
                    INT_ARG_REGS[ni]
                } else {
                    // 7th+ integer arg lives at [rbp + 16 + (ni - 6) * 8].
                    let caller_off = 16 + ((ni - 6) as i32) * 8;
                    mov_rm(&mut self.code, true, RAX, Mem::base(RBP, caller_off));
                    RAX
                };
                ni += 1;
                match self.local_homes[p] {
                    LocalHome::Reg(r) => {
                        if r != src_reg { mov_rr(&mut self.code, true, r, src_reg); }
                    }
                    LocalHome::Stack(off) => {
                        mov_mr(&mut self.code, true, Mem::base(RBP, off), src_reg);
                    }
                }
            }
        }
    }

    fn clear_unset_locals(&mut self) {
        for &l in &self.unset_locals {
            match self.local_homes[l] {
                LocalHome::Reg(r) => alu_rr(&mut self.code, Alu::Xor, false, r, r),
                LocalHome::Stack(off) => mov_mi(&mut self.code, true, Mem::base(RBP, off), 0),
            }
        }
    }

    fn load_int(&mut self, dst: u8, v: Value) {
        mov_rm(&mut self.code, true, dst, Mem::base(RBP, self.val_slot[v.0 as usize]));
    }

    fn store_int(&mut self, i: u32, src: u8) {
        mov_mr(&mut self.code, true, Mem::base(RBP, self.val_slot[i as usize]), src);
    }

    fn load_fp(&mut self, dst: u8, ty: Ty, v: Value) {
        let m = Mem::base(RBP, self.val_slot[v.0 as usize]);
        if ty == Ty::F32 { movss_rm(&mut self.code, dst, m); } else { movsd_rm(&mut self.code, dst, m); }
    }

    fn store_fp(&mut self, i: u32, ty: Ty, src: u8) {
        let m = Mem::base(RBP, self.val_slot[i as usize]);
        if ty == Ty::F32 { movss_mr(&mut self.code, m, src); } else { movsd_mr(&mut self.code, m, src); }
    }

    fn extend_abi(&mut self, ty: Ty, reg: u8) {
        match ty {
            Ty::I8 => movsx_rr8(&mut self.code, false, reg, reg),
            Ty::I16 => movsx_rr16(&mut self.code, false, reg, reg),
            Ty::U8 | Ty::Bool => movzx_rr8(&mut self.code, reg, reg),
            Ty::U16 => movzx_rr16(&mut self.code, reg, reg),
            Ty::U32 => mov_rr(&mut self.code, false, reg, reg),
            _ => {}
        }
    }

    fn emit_trap_jcc(&mut self, cc: Cc, trap: u32, pos: Pos) {
        let at = jcc_rel32(&mut self.code, cc, 0);
        if let Some(s) = self.trap_stubs.iter_mut().rev().take(4).find(|s| s.trap == trap && s.pos == pos) {
            s.jumps.push(at);
        } else {
            self.trap_stubs.push(TrapStub { trap, pos, jumps: vec![at] });
        }
    }

    fn emit_block(&mut self, f: &IrFn, _bi: usize, block: &Block) {
        let mut i = block.start;
        while i < block.end {
            // Batch consecutive `PrintStr`/`PrintVal`(int/bool)/`PrintFixed` into one `printf` call.
            if self.starts_print_batch(&f.insts[i as usize]) {
                i = self.emit_print_batch(f, i, block.end);
                continue;
            }
            self.emit_inst(f, i);
            i += 1;
        }
        self.emit_term(f, &block.term);
    }

    fn starts_print_batch(&self, inst: &Inst) -> bool {
        match inst {
            Inst::PrintStr(_) | Inst::PrintFixed { .. } => true,
            Inst::PrintVal { ty, .. } => !ty.is_float(),
            _ => false,
        }
    }

    fn emit_print_batch(&mut self, f: &IrFn, start: u32, end: u32) -> u32 {
        self.print_fmt.clear();
        let mut int_args: Vec<(Ty, Value)> = Vec::new();
        let mut fixed_val: Option<Value> = None;
        let mut i = start;
        while i < end {
            match &f.insts[i as usize] {
                Inst::PrintStr(s) => {
                    format_text(&mut self.print_fmt, &f.strs[*s as usize]);
                    i += 1;
                }
                Inst::PrintVal { ty, a } if !ty.is_float() => {
                    if int_args.len() >= MAX_PRINT_ARGS as usize || fixed_val.is_some() { break; }
                    if let Inst::Const { bits, .. } = f.insts[a.0 as usize] {
                        format_const(&mut self.print_fmt, *ty, bits);
                    } else {
                        self.print_fmt.extend_from_slice(format_spec(*ty).as_bytes());
                        int_args.push((*ty, *a));
                    }
                    i += 1;
                }
                Inst::PrintFixed { a, digits } => {
                    if !int_args.is_empty() || fixed_val.is_some() { break; }
                    let spec = format!("%.{digits}f");
                    self.print_fmt.extend_from_slice(spec.as_bytes());
                    fixed_val = Some(*a);
                    i += 1;
                    break;
                }
                _ => break,
            }
        }
        if let Some(a) = fixed_val {
            // NaN prints as "NaN" (Rust), not libc's "nan" / "-nan".
            let nan_fmt = {
                let mut v = Vec::new();
                let mut pos = self.print_fmt.len();
                // Replace the trailing %.Nf spec with "NaN".
                if let Some(p) = self.print_fmt.iter().rposition(|&b| b == b'%') {
                    pos = p;
                }
                v.extend_from_slice(&self.print_fmt[..pos]);
                v.extend_from_slice(b"NaN");
                v
            };
            let normal_id = self.intern_str(&self.print_fmt.clone());
            let nan_id = self.intern_str(&nan_fmt);
            self.load_fp(XMM0, Ty::F64, a);
            ucomisd(&mut self.code, XMM0, XMM0);
            let is_nan = jcc_rel32(&mut self.code, Cc::P, 0);
            self.addr(RDI, Target::Str(normal_id));
            mov_imm32(&mut self.code, false, RAX, 1); // 1 XMM arg
            let do_call = jmp_rel32(&mut self.code, 0);
            let nan_at = self.here();
            patch_rel32(&mut self.code, is_nan, nan_at);
            self.addr(RDI, Target::Str(nan_id));
            alu_rr(&mut self.code, Alu::Xor, false, RAX, RAX); // 0 XMM args
            let call_at = self.here();
            patch_rel32(&mut self.code, do_call, call_at);
            self.call(Target::Import(Import::Printf));
        } else {
            let fmt_id = self.intern_str(&self.print_fmt.clone());
            // Put args into rsi, rdx, rcx, r8, r9, then [rsp + 0..].
            // Load stack args first so we can use rax freely.
            for (idx, &(ty, val)) in int_args.iter().enumerate() {
                let dst = if idx < 5 { INT_ARG_REGS[idx + 1] } else { RAX };
                self.load_int(dst, val);
                if ty == Ty::Bool {
                    let t_id = self.bool_str(true);
                    let f_id = self.bool_str(false);
                    test_rr(&mut self.code, false, dst, dst);
                    self.addr(R10, Target::Str(t_id));
                    self.addr(R11, Target::Str(f_id));
                    cmovcc(&mut self.code, Cc::NE, true, R11, R10);
                    mov_rr(&mut self.code, true, dst, R11);
                }
                if idx >= 5 {
                    mov_mr(&mut self.code, true, Mem::base(RSP, ((idx - 5) * 8) as i32), dst);
                }
            }
            self.addr(RDI, Target::Str(fmt_id));
            alu_rr(&mut self.code, Alu::Xor, false, RAX, RAX); // 0 XMM args
            self.call(Target::Import(Import::Printf));
        }
        test_rr(&mut self.code, false, RAX, RAX);
        let ok = jcc_rel32(&mut self.code, Cc::NS, 0);
        self.call(Target::Runtime(Runtime::PrintError));
        let ok_at = self.here();
        patch_rel32(&mut self.code, ok, ok_at);
        i
    }

    fn emit_inst(&mut self, f: &IrFn, i: u32) {
        match &f.insts[i as usize] {
            Inst::Const { ty, bits } => {
                if ty.is_float() {
                    if *bits == 0 {
                        pxor(&mut self.code, XMM0, XMM0);
                    } else if *ty == Ty::F32 {
                        mov_imm32(&mut self.code, false, RAX, *bits as u32 as i32);
                        mov_xg(&mut self.code, false, XMM0, RAX);
                    } else {
                        mov_imm(&mut self.code, RAX, *bits, true);
                        mov_xg(&mut self.code, true, XMM0, RAX);
                    }
                    self.store_fp(i, *ty, XMM0);
                } else {
                    let v = match ty {
                        Ty::I8 => (*bits as i8) as i32 as u32 as u64,
                        Ty::I16 => (*bits as i16) as i32 as u32 as u64,
                        _ => *bits,
                    };
                    mov_imm(&mut self.code, RAX, v, true);
                    self.store_int(i, RAX);
                }
            }
            Inst::Checked => {
                mov_imm32(&mut self.code, false, RAX, 1);
                self.store_int(i, RAX);
            }
            Inst::Get(l) => {
                let ty = f.locals[l.0 as usize];
                match self.local_homes[l.0 as usize] {
                    LocalHome::Reg(r) => self.store_int(i, r),
                    LocalHome::Stack(off) => {
                        if ty.is_float() {
                            if ty == Ty::F32 {
                                movss_rm(&mut self.code, XMM0, Mem::base(RBP, off));
                            } else {
                                movsd_rm(&mut self.code, XMM0, Mem::base(RBP, off));
                            }
                            self.store_fp(i, ty, XMM0);
                        } else {
                            mov_rm(&mut self.code, true, RAX, Mem::base(RBP, off));
                            self.store_int(i, RAX);
                        }
                    }
                }
            }
            Inst::Set(l, v) => {
                let ty = f.locals[l.0 as usize];
                match self.local_homes[l.0 as usize] {
                    LocalHome::Reg(r) => self.load_int(r, *v),
                    LocalHome::Stack(off) => {
                        if ty.is_float() {
                            self.load_fp(XMM0, ty, *v);
                            if ty == Ty::F32 {
                                movss_mr(&mut self.code, Mem::base(RBP, off), XMM0);
                            } else {
                                movsd_mr(&mut self.code, Mem::base(RBP, off), XMM0);
                            }
                        } else {
                            self.load_int(RAX, *v);
                            mov_mr(&mut self.code, true, Mem::base(RBP, off), RAX);
                        }
                    }
                }
            }
            Inst::Bin { op, ty, a, b, trap, pos } => self.emit_bin(i, *op, *ty, *a, *b, *trap, *pos),
            Inst::Cmp { op, ty, a, b } => self.emit_cmp(i, *op, *ty, *a, *b),
            Inst::Not { ty, a } => {
                self.load_int(RAX, *a);
                if *ty == Ty::Bool {
                    alu_ri(&mut self.code, Alu::Xor, false, RAX, 1);
                } else {
                    not(&mut self.code, ty.bits() == 64, RAX);
                    self.extend_abi(*ty, RAX);
                }
                self.store_int(i, RAX);
            }
            Inst::Neg { ty, a, trap, pos } => {
                if ty.is_float() {
                    self.load_fp(XMM0, *ty, *a);
                    if *ty == Ty::F32 {
                        mov_imm32(&mut self.code, false, RAX, i32::MIN);
                        mov_xg(&mut self.code, false, XMM1, RAX);
                        xorps_rr(&mut self.code, XMM0, XMM1);
                    } else {
                        mov_imm64(&mut self.code, RAX, 1u64 << 63);
                        mov_xg(&mut self.code, true, XMM1, RAX);
                        xorpd_rr(&mut self.code, XMM0, XMM1);
                    }
                    self.store_fp(i, *ty, XMM0);
                } else {
                    self.load_int(RAX, *a);
                    match ty {
                        Ty::I8 => {
                            neg8(&mut self.code, RAX);
                            if *trap { self.emit_trap_jcc(Cc::O, T_NEG, *pos); }
                            movsx_rr8(&mut self.code, false, RAX, RAX);
                        }
                        Ty::I16 => {
                            neg16(&mut self.code, RAX);
                            if *trap { self.emit_trap_jcc(Cc::O, T_NEG, *pos); }
                            movsx_rr16(&mut self.code, false, RAX, RAX);
                        }
                        Ty::I32 => {
                            neg(&mut self.code, false, RAX);
                            if *trap { self.emit_trap_jcc(Cc::O, T_NEG, *pos); }
                        }
                        Ty::I64 => {
                            neg(&mut self.code, true, RAX);
                            if *trap { self.emit_trap_jcc(Cc::O, T_NEG, *pos); }
                        }
                        _ => unreachable!(),
                    }
                    self.store_int(i, RAX);
                }
            }
            Inst::Cast { from, to, a } => self.emit_cast(i, *from, *to, *a),
            Inst::Float { op, ty, a } => self.emit_float(i, *op, *ty, *a),
            Inst::Fma { ty, a, b, c } => {
                self.load_fp(XMM0, *ty, *a);
                self.load_fp(XMM1, *ty, *b);
                self.load_fp(XMM2, *ty, *c);
                let imp = if *ty == Ty::F32 { Import::FmaF } else { Import::C(CFn::Fma) };
                self.call(Target::Import(imp));
                self.store_fp(i, *ty, XMM0);
            }
            Inst::Bit { op, ty, a } => self.emit_bit(i, *op, *ty, *a),
            Inst::Rotate { left, ty, a, b } => {
                self.load_int(RAX, *a);
                self.load_int(RCX, *b);
                let op = if *left { Shift::Rol } else { Shift::Ror };
                match ty.bits() {
                    8 => { shift8_cl(&mut self.code, op, RAX); self.extend_abi(*ty, RAX); }
                    16 => { shift16_cl(&mut self.code, op, RAX); self.extend_abi(*ty, RAX); }
                    32 => shift_cl(&mut self.code, op, false, RAX),
                    64 => shift_cl(&mut self.code, op, true, RAX),
                    _ => unreachable!(),
                }
                self.store_int(i, RAX);
            }
            Inst::MulHi { ty, a, b } => {
                let x = ty.bits() == 64;
                self.load_int(RAX, *a);
                self.load_int(RCX, *b);
                if ty.is_signed() {
                    imul1(&mut self.code, x, RCX);
                } else {
                    mul1(&mut self.code, x, RCX);
                }
                self.store_int(i, RDX);
            }
            Inst::Call { callee, args, ret, caller } => {
                self.emit_call_args(f, args);
                self.call(Target::Func(*callee));
                if *caller != Pos::default() && *caller != Pos::LIBRARY {
                    self.callers.push(Caller { at: self.here() as u32, func: f.sym, pos: *caller });
                }
                self.store_call_ret(i, *ret);
            }
            Inst::CallAt { args, ret } => {
                let fn_val = *args.last().unwrap();
                let call_args = &args[..args.len() - 1];
                self.emit_call_args(f, call_args);
                self.load_int(R11, fn_val);
                call_reg(&mut self.code, R11);
                self.store_call_ret(i, *ret);
            }
            Inst::CallC { f: cfn, args } => {
                self.emit_call_args(f, args);
                // Variadic C calls (`open`, `openat`, `fcntl`, `syscall`) require `al` = XMM arg count.
                let n_fp = args.iter().filter(|v| self.val_ty(f, **v).is_float()).count() as i32;
                if n_fp == 0 {
                    alu_rr(&mut self.code, Alu::Xor, false, RAX, RAX);
                } else {
                    mov_imm32(&mut self.code, false, RAX, n_fp);
                }
                let target = if *cfn == CFn::Abort { Target::Runtime(Runtime::Abort) } else { Target::Import(Import::C(*cfn)) };
                self.call(target);
                self.store_call_ret(i, cfn.sig().1);
            }
            Inst::FnAddr(sym) => {
                self.addr(RAX, Target::Func(*sym));
                self.store_int(i, RAX);
            }
            Inst::Atomic { op, ty, args } => self.emit_atomic(f, i, *op, *ty, args),
            Inst::SlotAddr(s) => {
                lea(&mut self.code, true, RAX, Mem::base(RBP, self.slot_offs[s.0 as usize]));
                self.store_int(i, RAX);
            }
            Inst::StrAddr(s) => {
                let id = self.intern_str(f.strs[*s as usize].as_bytes());
                self.addr(RAX, Target::Str(id));
                self.store_int(i, RAX);
            }
            Inst::TableAddr(n) => {
                self.addr(RAX, Target::Table(*n));
                self.store_int(i, RAX);
            }
            Inst::Load { ty, addr, off } => {
                self.load_int(RAX, *addr);
                let m = Mem::base(RAX, *off);
                match ty {
                    Ty::F32 => { movss_rm(&mut self.code, XMM0, m); self.store_fp(i, *ty, XMM0); }
                    Ty::F64 => { movsd_rm(&mut self.code, XMM0, m); self.store_fp(i, *ty, XMM0); }
                    Ty::I8 => { movsx_rm8(&mut self.code, false, RAX, m); self.store_int(i, RAX); }
                    Ty::I16 => { movsx_rm16(&mut self.code, false, RAX, m); self.store_int(i, RAX); }
                    Ty::U8 | Ty::Bool => { movzx_rm8(&mut self.code, RAX, m); self.store_int(i, RAX); }
                    Ty::U16 => { movzx_rm16(&mut self.code, RAX, m); self.store_int(i, RAX); }
                    Ty::I32 | Ty::U32 => { mov_rm(&mut self.code, false, RAX, m); self.store_int(i, RAX); }
                    Ty::I64 | Ty::U64 | Ty::Usize => { mov_rm(&mut self.code, true, RAX, m); self.store_int(i, RAX); }
                    Ty::Unit => unreachable!(),
                }
            }
            Inst::Store { ty, addr, off, a } => {
                self.load_int(RAX, *addr);
                let m = Mem::base(RAX, *off);
                if ty.is_float() {
                    self.load_fp(XMM0, *ty, *a);
                    if *ty == Ty::F32 { movss_mr(&mut self.code, m, XMM0); } else { movsd_mr(&mut self.code, m, XMM0); }
                } else {
                    self.load_int(RCX, *a);
                    match ty.size() {
                        1 => mov_mr8(&mut self.code, m, RCX),
                        2 => mov_mr16(&mut self.code, m, RCX),
                        4 => mov_mr(&mut self.code, false, m, RCX),
                        8 => mov_mr(&mut self.code, true, m, RCX),
                        _ => unreachable!(),
                    }
                }
            }
            Inst::Copy { to, from, size, .. } => {
                if *size == 0 { return; }
                if *size <= 128 {
                    self.load_int(RDI, *to);
                    self.load_int(RSI, *from);
                    let mut done = 0i32;
                    let total = *size as i32;
                    while total - done >= 16 {
                        movdqu_rm(&mut self.code, XMM0, Mem::base(RSI, done));
                        movdqu_mr(&mut self.code, Mem::base(RDI, done), XMM0);
                        done += 16;
                    }
                    if total - done >= 8 {
                        mov_rm(&mut self.code, true, RAX, Mem::base(RSI, done));
                        mov_mr(&mut self.code, true, Mem::base(RDI, done), RAX);
                        done += 8;
                    }
                    if total - done >= 4 {
                        mov_rm(&mut self.code, false, RAX, Mem::base(RSI, done));
                        mov_mr(&mut self.code, false, Mem::base(RDI, done), RAX);
                        done += 4;
                    }
                    if total - done >= 2 {
                        movzx_rm16(&mut self.code, RAX, Mem::base(RSI, done));
                        mov_mr16(&mut self.code, Mem::base(RDI, done), RAX);
                        done += 2;
                    }
                    if total - done >= 1 {
                        movzx_rm8(&mut self.code, RAX, Mem::base(RSI, done));
                        mov_mr8(&mut self.code, Mem::base(RDI, done), RAX);
                    }
                } else {
                    self.load_int(RDI, *to);
                    self.load_int(RSI, *from);
                    mov_imm(&mut self.code, RDX, *size as u64, true);
                    self.call(Target::Import(Import::C(CFn::Memcpy)));
                }
            }
            Inst::Bounds { index, len, pos } => {
                self.load_int(RAX, *index);
                self.load_int(RCX, *len);
                alu_rr(&mut self.code, Alu::Cmp, true, RAX, RCX);
                let jump = jcc_rel32(&mut self.code, Cc::AE, 0);
                self.bounds_stubs.push(BoundsStub {
                    pos: *pos,
                    index: *index,
                    len: *len,
                    jump,
                    index_off: self.val_slot[index.0 as usize],
                    len_off: self.val_slot[len.0 as usize],
                });
            }
            Inst::PrintVal { ty, a } => {
                debug_assert!(ty.is_float());
                self.load_fp(XMM0, *ty, *a);
                let rt = if *ty == Ty::F32 { Runtime::PrintF32 } else { Runtime::PrintF64 };
                self.call(Target::Runtime(rt));
            }
            Inst::PrintBytes { addr, len } => {
                self.load_int(RDI, *addr);
                self.load_int(RSI, *len);
                self.call(Target::Runtime(Runtime::PrintBytes));
            }
            Inst::Format { ty, a, buf, debug } => {
                let mode = format_mode(*ty, *debug);
                self.load_int(RDI, *buf);
                mov_imm32(&mut self.code, false, RDX, mode as i32);
                if ty.is_float() {
                    self.load_fp(XMM0, *ty, *a);
                    self.call(Target::Runtime(Runtime::FormatF64));
                } else {
                    self.load_int(RSI, *a);
                    self.call(Target::Runtime(Runtime::FormatInt));
                }
                self.store_int(i, RAX);
            }
            Inst::FormatFixed { a, buf, digits } => {
                self.load_int(RDI, *buf);
                mov_imm32(&mut self.code, false, RDX, (FORMAT_FIXED + *digits) as i32);
                self.load_fp(XMM0, Ty::F64, *a);
                self.call(Target::Runtime(Runtime::FormatF64));
                self.store_int(i, RAX);
            }
            Inst::PanicBytes { addr, len, pos } => {
                self.load_int(R8, *addr);
                self.load_int(R9, *len);
                self.emit_position(*pos);
                let at = jmp_rel32(&mut self.code, 0);
                self.panic_bytes_jumps.push(at);
            }
            Inst::PrintStr(_) | Inst::PrintFixed { .. } => unreachable!("handled by emit_print_batch"),
        }
    }

    fn emit_bin(&mut self, i: u32, op: BinOp, ty: Ty, a: Value, b: Value, trap: bool, pos: Pos) {
        if ty.is_float() {
            let single = ty == Ty::F32;
            self.load_fp(XMM0, ty, a);
            self.load_fp(XMM1, ty, b);
            match op {
                BinOp::Add => fp_rr(&mut self.code, FpOp::Add, single, XMM0, XMM1),
                BinOp::Sub => fp_rr(&mut self.code, FpOp::Sub, single, XMM0, XMM1),
                BinOp::Mul => fp_rr(&mut self.code, FpOp::Mul, single, XMM0, XMM1),
                BinOp::Div => fp_rr(&mut self.code, FpOp::Div, single, XMM0, XMM1),
                BinOp::Rem => {
                    if single {
                        cvtss2sd(&mut self.code, XMM0, XMM0);
                        cvtss2sd(&mut self.code, XMM1, XMM1);
                        self.call(Target::Import(Import::Fmod));
                        cvtsd2ss(&mut self.code, XMM0, XMM0);
                    } else {
                        self.call(Target::Import(Import::Fmod));
                    }
                }
                _ => unreachable!(),
            }
            self.store_fp(i, ty, XMM0);
            return;
        }

        let x = ty.bits() == 64;
        self.load_int(RAX, a);
        self.load_int(RCX, b);

        match op {
            BinOp::Add | BinOp::Sub => {
                let alu = if op == BinOp::Add { Alu::Add } else { Alu::Sub };
                let trap_id = if op == BinOp::Add { T_ADD } else { T_SUB };
                let cc = if ty.is_signed() { Cc::O } else { Cc::B };
                match ty.bits() {
                    8 => {
                        alu8_rr(&mut self.code, alu, RAX, RCX);
                        if trap { self.emit_trap_jcc(cc, trap_id, pos); }
                        self.extend_abi(ty, RAX);
                    }
                    16 => {
                        alu16_rr(&mut self.code, alu, RAX, RCX);
                        if trap { self.emit_trap_jcc(cc, trap_id, pos); }
                        self.extend_abi(ty, RAX);
                    }
                    32 | 64 => {
                        alu_rr(&mut self.code, alu, x, RAX, RCX);
                        if trap { self.emit_trap_jcc(cc, trap_id, pos); }
                    }
                    _ => unreachable!(),
                }
            }
            BinOp::Mul => {
                match (ty.is_signed(), ty.bits()) {
                    (true, 8) => {
                        imul8(&mut self.code, RCX);
                        if trap { self.emit_trap_jcc(Cc::O, T_MUL, pos); }
                        movsx_rr8(&mut self.code, false, RAX, RAX);
                    }
                    (false, 8) => {
                        mul8(&mut self.code, RCX);
                        if trap { self.emit_trap_jcc(Cc::B, T_MUL, pos); }
                        movzx_rr8(&mut self.code, RAX, RAX);
                    }
                    (true, 16) => {
                        imul16(&mut self.code, RCX);
                        if trap { self.emit_trap_jcc(Cc::O, T_MUL, pos); }
                        movsx_rr16(&mut self.code, false, RAX, RAX);
                    }
                    (false, 16) => {
                        mul16(&mut self.code, RCX);
                        if trap { self.emit_trap_jcc(Cc::B, T_MUL, pos); }
                        movzx_rr16(&mut self.code, RAX, RAX);
                    }
                    (true, 32 | 64) => {
                        imul_rr(&mut self.code, x, RAX, RCX);
                        if trap { self.emit_trap_jcc(Cc::O, T_MUL, pos); }
                    }
                    (false, 32 | 64) => {
                        if trap {
                            mul1(&mut self.code, x, RCX);
                            self.emit_trap_jcc(Cc::B, T_MUL, pos);
                        } else {
                            imul_rr(&mut self.code, x, RAX, RCX);
                        }
                    }
                    _ => unreachable!(),
                }
            }
            BinOp::Div | BinOp::Rem => {
                let is_div = op == BinOp::Div;
                let zero_trap = if is_div { T_DIV_ZERO } else { T_REM_ZERO };
                let ovf_trap = if is_div { T_DIV } else { T_REM };
                // Check divisor == 0 (in 32-bit for narrow/32-bit types, 64-bit for 64-bit).
                test_rr(&mut self.code, x, RCX, RCX);
                self.emit_trap_jcc(Cc::E, zero_trap, pos);
                if ty.is_signed() {
                    // Guard against signed MIN / -1 (always trap if `trap`, else wrap: MIN / -1 = MIN, MIN % -1 = 0).
                    let min_val: i64 = match ty.bits() {
                        8 => i8::MIN as i64,
                        16 => i16::MIN as i64,
                        32 => i32::MIN as i64,
                        64 => i64::MIN,
                        _ => unreachable!(),
                    };
                    alu_ri(&mut self.code, Alu::Cmp, x, RCX, -1);
                    let not_neg1 = jcc_rel32(&mut self.code, Cc::NE, 0);
                    if x {
                        mov_imm64(&mut self.code, R11, min_val as u64);
                        alu_rr(&mut self.code, Alu::Cmp, true, RAX, R11);
                    } else {
                        alu_ri(&mut self.code, Alu::Cmp, false, RAX, min_val as i32);
                    }
                    if trap {
                        self.emit_trap_jcc(Cc::E, ovf_trap, pos);
                        let at = self.here();
                        patch_rel32(&mut self.code, not_neg1, at);
                        if x { cqo(&mut self.code); } else { cdq(&mut self.code); }
                        idiv(&mut self.code, x, RCX);
                        if !is_div { mov_rr(&mut self.code, x, RAX, RDX); }
                    } else {
                        let not_min = jcc_rel32(&mut self.code, Cc::NE, 0);
                        // Unchecked MIN / -1 -> MIN (already in RAX), MIN % -1 -> 0.
                        if !is_div { alu_rr(&mut self.code, Alu::Xor, false, RAX, RAX); }
                        let done = jmp_rel32(&mut self.code, 0);
                        let do_div = self.here();
                        patch_rel32(&mut self.code, not_neg1, do_div);
                        patch_rel32(&mut self.code, not_min, do_div);
                        if x { cqo(&mut self.code); } else { cdq(&mut self.code); }
                        idiv(&mut self.code, x, RCX);
                        if !is_div { mov_rr(&mut self.code, x, RAX, RDX); }
                        let done_at = self.here();
                        patch_rel32(&mut self.code, done, done_at);
                    }
                    // Narrow signed division can't change sign extension except MIN/-1 (handled above).
                    self.extend_abi(ty, RAX);
                } else {
                    alu_rr(&mut self.code, Alu::Xor, false, RDX, RDX);
                    div(&mut self.code, x, RCX);
                    if !is_div { mov_rr(&mut self.code, x, RAX, RDX); }
                }
            }
            BinOp::And | BinOp::Or | BinOp::Xor => {
                let alu = match op { BinOp::And => Alu::And, BinOp::Or => Alu::Or, _ => Alu::Xor };
                alu_rr(&mut self.code, alu, x, RAX, RCX);
                // Narrow types keep their sign/zero extension through bitwise ops.
            }
            BinOp::Shl | BinOp::Shr => {
                let bits = ty.bits();
                if trap {
                    // Shift amount `b` is U64 in Pon IR: trap if `b >= bits` (unsigned).
                    alu_ri(&mut self.code, Alu::Cmp, true, RCX, bits as i32);
                    self.emit_trap_jcc(Cc::AE, if op == BinOp::Shl { T_SHL } else { T_SHR }, pos);
                }
                let sop = if op == BinOp::Shl {
                    Shift::Shl
                } else if ty.is_signed() {
                    Shift::Sar
                } else {
                    Shift::Shr
                };
                match bits {
                    8 => {
                        alu_ri(&mut self.code, Alu::And, false, RCX, 7);
                        shift8_cl(&mut self.code, sop, RAX);
                        self.extend_abi(ty, RAX);
                    }
                    16 => {
                        alu_ri(&mut self.code, Alu::And, false, RCX, 15);
                        shift16_cl(&mut self.code, sop, RAX);
                        self.extend_abi(ty, RAX);
                    }
                    32 | 64 => {
                        // x86 hardware masks `cl` by 31 (32-bit) / 63 (64-bit), matching Rust wrapping shifts!
                        shift_cl(&mut self.code, sop, x, RAX);
                    }
                    _ => unreachable!(),
                }
            }
        }
        self.store_int(i, RAX);
    }

    fn emit_cmp(&mut self, i: u32, op: CmpOp, ty: Ty, a: Value, b: Value) {
        if ty.is_float() {
            let single = ty == Ty::F32;
            self.load_fp(XMM0, ty, a);
            self.load_fp(XMM1, ty, b);
            let ucomi = |code: &mut Vec<u8>, x0, x1| {
                if single { ucomiss(code, x0, x1); } else { ucomisd(code, x0, x1); }
            };
            match op {
                CmpOp::Eq => {
                    // Ordered equal: ZF=1 && PF=0
                    ucomi(&mut self.code, XMM0, XMM1);
                    setcc(&mut self.code, Cc::E, RAX);
                    setcc(&mut self.code, Cc::NP, RCX);
                    alu8_rr(&mut self.code, Alu::And, RAX, RCX);
                    movzx_rr8(&mut self.code, RAX, RAX);
                }
                CmpOp::Ne => {
                    // Unordered or not equal: ZF=0 || PF=1
                    ucomi(&mut self.code, XMM0, XMM1);
                    setcc(&mut self.code, Cc::NE, RAX);
                    setcc(&mut self.code, Cc::P, RCX);
                    alu8_rr(&mut self.code, Alu::Or, RAX, RCX);
                    movzx_rr8(&mut self.code, RAX, RAX);
                }
                CmpOp::Gt => {
                    // CF=0 && ZF=0 -> false on NaN (where CF=1, ZF=1, PF=1)
                    ucomi(&mut self.code, XMM0, XMM1);
                    setcc(&mut self.code, Cc::A, RAX);
                    movzx_rr8(&mut self.code, RAX, RAX);
                }
                CmpOp::Ge => {
                    // CF=0 -> false on NaN
                    ucomi(&mut self.code, XMM0, XMM1);
                    setcc(&mut self.code, Cc::AE, RAX);
                    movzx_rr8(&mut self.code, RAX, RAX);
                }
                CmpOp::Lt => {
                    // Swap operands: b > a -> false on NaN
                    ucomi(&mut self.code, XMM1, XMM0);
                    setcc(&mut self.code, Cc::A, RAX);
                    movzx_rr8(&mut self.code, RAX, RAX);
                }
                CmpOp::Le => {
                    // Swap operands: b >= a -> false on NaN
                    ucomi(&mut self.code, XMM1, XMM0);
                    setcc(&mut self.code, Cc::AE, RAX);
                    movzx_rr8(&mut self.code, RAX, RAX);
                }
            }
            self.store_int(i, RAX);
            return;
        }

        let x = ty.bits() == 64;
        self.load_int(RAX, a);
        self.load_int(RCX, b);
        alu_rr(&mut self.code, Alu::Cmp, x, RAX, RCX);
        let cc = match (op, ty.is_signed()) {
            (CmpOp::Eq, _) => Cc::E,
            (CmpOp::Ne, _) => Cc::NE,
            (CmpOp::Lt, true) => Cc::L,
            (CmpOp::Le, true) => Cc::LE,
            (CmpOp::Gt, true) => Cc::G,
            (CmpOp::Ge, true) => Cc::GE,
            (CmpOp::Lt, false) => Cc::B,
            (CmpOp::Le, false) => Cc::BE,
            (CmpOp::Gt, false) => Cc::A,
            (CmpOp::Ge, false) => Cc::AE,
        };
        setcc(&mut self.code, cc, RAX);
        movzx_rr8(&mut self.code, RAX, RAX);
        self.store_int(i, RAX);
    }

    fn emit_cast(&mut self, i: u32, from: Ty, to: Ty, a: Value) {
        if from == to {
            if from.is_float() {
                self.load_fp(XMM0, from, a);
                self.store_fp(i, to, XMM0);
            } else {
                self.load_int(RAX, a);
                self.store_int(i, RAX);
            }
            return;
        }
        // Float <-> Float
        if from.is_float() && to.is_float() {
            self.load_fp(XMM0, from, a);
            if from == Ty::F32 { cvtss2sd(&mut self.code, XMM0, XMM0); } else { cvtsd2ss(&mut self.code, XMM0, XMM0); }
            self.store_fp(i, to, XMM0);
            return;
        }
        // Int -> Float
        if to.is_float() {
            let single = to == Ty::F32;
            self.load_int(RAX, a);
            match from {
                Ty::I8 | Ty::I16 | Ty::I32 => cvtsi2fp(&mut self.code, single, false, XMM0, RAX),
                Ty::I64 => cvtsi2fp(&mut self.code, single, true, XMM0, RAX),
                Ty::U8 | Ty::U16 | Ty::U32 | Ty::Bool => {
                    // Zero-extended in RAX, fits in signed 64-bit!
                    cvtsi2fp(&mut self.code, single, true, XMM0, RAX);
                }
                Ty::U64 | Ty::Usize => {
                    // Unsigned 64-bit -> f64/f32 with exact round-to-nearest-even when bit 63 is set.
                    test_rr(&mut self.code, true, RAX, RAX);
                    let neg = jcc_rel32(&mut self.code, Cc::S, 0);
                    cvtsi2fp(&mut self.code, single, true, XMM0, RAX);
                    let done = jmp_rel32(&mut self.code, 0);
                    let neg_at = self.here();
                    patch_rel32(&mut self.code, neg, neg_at);
                    mov_rr(&mut self.code, true, RCX, RAX);
                    shift_imm(&mut self.code, Shift::Shr, true, RAX, 1);
                    alu_ri(&mut self.code, Alu::And, false, RCX, 1);
                    alu_rr(&mut self.code, Alu::Or, true, RAX, RCX);
                    cvtsi2fp(&mut self.code, single, true, XMM0, RAX);
                    fp_rr(&mut self.code, FpOp::Add, single, XMM0, XMM0);
                    let done_at = self.here();
                    patch_rel32(&mut self.code, done, done_at);
                }
                _ => unreachable!(),
            }
            self.store_fp(i, to, XMM0);
            return;
        }
        // Float -> Int (Rust saturating cast!)
        if from.is_float() {
            let single = from == Ty::F32;
            self.load_fp(XMM0, from, a);
            // Widen f32 -> f64 once so one exact saturation path covers both f32 and f64!
            // Widening f32 -> f64 is exact for every finite value, preserves ±Inf and NaN.
            if single {
                cvtss2sd(&mut self.code, XMM0, XMM0);
            }
            match to {
                Ty::U64 | Ty::Usize => {
                    // NaN -> 0; <= 0.0 -> 0; >= 2^64 -> u64::MAX;
                    // [0, 2^63) -> cvttsd2si; [2^63, 2^64) -> cvttsd2si(x - 2^63) + 2^63.
                    mov_imm64(&mut self.code, RCX, (9223372036854775808.0f64).to_bits()); // 2^63
                    mov_xg(&mut self.code, true, XMM1, RCX);
                    ucomisd(&mut self.code, XMM0, XMM1);
                    let is_nan = jcc_rel32(&mut self.code, Cc::P, 0);
                    let ge_2p63 = jcc_rel32(&mut self.code, Cc::AE, 0);
                    // x < 2^63 (and not NaN): check <= 0.0 -> 0
                    pxor(&mut self.code, XMM2, XMM2);
                    ucomisd(&mut self.code, XMM0, XMM2);
                    let le_zero = jcc_rel32(&mut self.code, Cc::BE, 0);
                    cvttfp2si(&mut self.code, false, true, RAX, XMM0);
                    let done1 = jmp_rel32(&mut self.code, 0);

                    let ge_at = self.here();
                    patch_rel32(&mut self.code, ge_2p63, ge_at);
                    mov_imm64(&mut self.code, RCX, (18446744073709551616.0f64).to_bits()); // 2^64
                    mov_xg(&mut self.code, true, XMM2, RCX);
                    ucomisd(&mut self.code, XMM0, XMM2);
                    let ge_2p64 = jcc_rel32(&mut self.code, Cc::AE, 0);
                    fp_rr(&mut self.code, FpOp::Sub, false, XMM0, XMM1);
                    cvttfp2si(&mut self.code, false, true, RAX, XMM0);
                    mov_imm64(&mut self.code, R11, 1u64 << 63);
                    alu_rr(&mut self.code, Alu::Add, true, RAX, R11);
                    let done2 = jmp_rel32(&mut self.code, 0);

                    let sat_max = self.here();
                    patch_rel32(&mut self.code, ge_2p64, sat_max);
                    mov_imm32(&mut self.code, true, RAX, -1); // u64::MAX
                    let done3 = jmp_rel32(&mut self.code, 0);

                    let sat_zero = self.here();
                    patch_rel32(&mut self.code, is_nan, sat_zero);
                    patch_rel32(&mut self.code, le_zero, sat_zero);
                    alu_rr(&mut self.code, Alu::Xor, false, RAX, RAX);

                    let done_at = self.here();
                    patch_rel32(&mut self.code, done1, done_at);
                    patch_rel32(&mut self.code, done2, done_at);
                    patch_rel32(&mut self.code, done3, done_at);
                }
                _ => {
                    // Saturate to i64 first (covers i64 directly, and i8/i16/i32/u8/u16/u32 via clamp!):
                    // cvttsd2si gives exact i64 for [-2^63, 2^63) AND i64::MIN for < -2^63 & -Inf!
                    cvttfp2si(&mut self.code, false, true, RAX, XMM0);
                    mov_imm64(&mut self.code, RCX, (9223372036854775808.0f64).to_bits()); // +2^63
                    mov_xg(&mut self.code, true, XMM1, RCX);
                    ucomisd(&mut self.code, XMM0, XMM1);
                    let is_nan = jcc_rel32(&mut self.code, Cc::P, 0);
                    let not_hi = jcc_rel32(&mut self.code, Cc::B, 0);
                    mov_imm64(&mut self.code, RAX, i64::MAX as u64);
                    let done1 = jmp_rel32(&mut self.code, 0);
                    let nan_at = self.here();
                    patch_rel32(&mut self.code, is_nan, nan_at);
                    alu_rr(&mut self.code, Alu::Xor, false, RAX, RAX);
                    let done_at = self.here();
                    patch_rel32(&mut self.code, not_hi, done_at);
                    patch_rel32(&mut self.code, done1, done_at);

                    // Clamp i64 in RAX to target integer range for types narrower than 64 bits.
                    if to != Ty::I64 {
                        let (lo, hi): (i64, i64) = match to {
                            Ty::I8 => (i8::MIN as i64, i8::MAX as i64),
                            Ty::I16 => (i16::MIN as i64, i16::MAX as i64),
                            Ty::I32 => (i32::MIN as i64, i32::MAX as i64),
                            Ty::U8 => (0, u8::MAX as i64),
                            Ty::U16 => (0, u16::MAX as i64),
                            Ty::U32 => (0, u32::MAX as i64),
                            _ => unreachable!(),
                        };
                        mov_imm(&mut self.code, RCX, lo as u64, true);
                        alu_rr(&mut self.code, Alu::Cmp, true, RAX, RCX);
                        cmovcc(&mut self.code, Cc::L, true, RAX, RCX);
                        mov_imm(&mut self.code, RCX, hi as u64, true);
                        alu_rr(&mut self.code, Alu::Cmp, true, RAX, RCX);
                        cmovcc(&mut self.code, Cc::G, true, RAX, RCX);
                        self.extend_abi(to, RAX);
                    }
                }
            }
            self.store_int(i, RAX);
            return;
        }
        // Int -> Int
        self.load_int(RAX, a);
        match (from, to) {
            (Ty::I8 | Ty::I16 | Ty::I32, Ty::I64 | Ty::U64 | Ty::Usize) => {
                // `from` is sign-extended to 32 bits; sign-extend 32 -> 64.
                movsxd_rr(&mut self.code, RAX, RAX);
            }
            _ => self.extend_abi(to, RAX),
        }
        self.store_int(i, RAX);
    }

    fn emit_float(&mut self, i: u32, op: FloatOp, ty: Ty, a: Value) {
        let single = ty == Ty::F32;
        self.load_fp(XMM0, ty, a);
        match op {
            FloatOp::Sqrt => fp_rr(&mut self.code, FpOp::Sqrt, single, XMM0, XMM0),
            FloatOp::Abs => {
                if single {
                    mov_imm32(&mut self.code, false, RAX, 0x7FFF_FFFF);
                    mov_xg(&mut self.code, false, XMM1, RAX);
                    andps_rr(&mut self.code, XMM0, XMM1);
                } else {
                    mov_imm64(&mut self.code, RAX, 0x7FFF_FFFF_FFFF_FFFF);
                    mov_xg(&mut self.code, true, XMM1, RAX);
                    andpd_rr(&mut self.code, XMM0, XMM1);
                }
            }
            FloatOp::Floor | FloatOp::Ceil | FloatOp::Trunc | FloatOp::Round => {
                let imp = match op {
                    FloatOp::Floor => Import::Floor,
                    FloatOp::Ceil => Import::Ceil,
                    FloatOp::Trunc => Import::Trunc,
                    FloatOp::Round => Import::Round,
                    _ => unreachable!(),
                };
                // On x86-64 v1 (no SSE4.1), call libm. Widening f32 -> f64 -> f32 is exact for all rounding ops.
                if single {
                    cvtss2sd(&mut self.code, XMM0, XMM0);
                    self.call(Target::Import(imp));
                    cvtsd2ss(&mut self.code, XMM0, XMM0);
                } else {
                    self.call(Target::Import(imp));
                }
            }
        }
        self.store_fp(i, ty, XMM0);
    }

    fn emit_bit(&mut self, i: u32, op: BitOp, ty: Ty, a: Value) {
        let bits = ty.bits();
        let x = bits == 64;
        self.load_int(RAX, a);
        // Zero-extend narrow inputs before bit-counting / scanning.
        match bits {
            8 => movzx_rr8(&mut self.code, RAX, RAX),
            16 => movzx_rr16(&mut self.code, RAX, RAX),
            32 => mov_rr(&mut self.code, false, RAX, RAX),
            _ => {}
        }
        match op {
            BitOp::LeadingZeros => {
                mov_imm32(&mut self.code, false, RDX, bits as i32);
                test_rr(&mut self.code, x, RAX, RAX);
                let zero = jcc_rel32(&mut self.code, Cc::E, 0);
                bsr(&mut self.code, x, RAX, RAX);
                alu_ri(&mut self.code, Alu::Xor, false, RAX, (bits - 1) as i32);
                mov_rr(&mut self.code, false, RDX, RAX);
                let at = self.here();
                patch_rel32(&mut self.code, zero, at);
                mov_rr(&mut self.code, false, RAX, RDX);
            }
            BitOp::TrailingZeros => {
                mov_imm32(&mut self.code, false, RDX, bits as i32);
                test_rr(&mut self.code, x, RAX, RAX);
                let zero = jcc_rel32(&mut self.code, Cc::E, 0);
                bsf(&mut self.code, x, RAX, RAX);
                mov_rr(&mut self.code, false, RDX, RAX);
                let at = self.here();
                patch_rel32(&mut self.code, zero, at);
                mov_rr(&mut self.code, false, RAX, RDX);
            }
            BitOp::CountOnes => {
                // Pure x86-64 v1 SWAR popcount (no POPCNT instruction needed).
                if x {
                    mov_rr(&mut self.code, true, RCX, RAX);
                    shift_imm(&mut self.code, Shift::Shr, true, RCX, 1);
                    mov_imm64(&mut self.code, RDX, 0x5555_5555_5555_5555);
                    alu_rr(&mut self.code, Alu::And, true, RCX, RDX);
                    alu_rr(&mut self.code, Alu::Sub, true, RAX, RCX);

                    mov_imm64(&mut self.code, RDX, 0x3333_3333_3333_3333);
                    mov_rr(&mut self.code, true, RCX, RAX);
                    shift_imm(&mut self.code, Shift::Shr, true, RCX, 2);
                    alu_rr(&mut self.code, Alu::And, true, RAX, RDX);
                    alu_rr(&mut self.code, Alu::And, true, RCX, RDX);
                    alu_rr(&mut self.code, Alu::Add, true, RAX, RCX);

                    mov_rr(&mut self.code, true, RCX, RAX);
                    shift_imm(&mut self.code, Shift::Shr, true, RCX, 4);
                    alu_rr(&mut self.code, Alu::Add, true, RAX, RCX);
                    mov_imm64(&mut self.code, RDX, 0x0F0F_0F0F_0F0F_0F0F);
                    alu_rr(&mut self.code, Alu::And, true, RAX, RDX);
                    mov_imm64(&mut self.code, RDX, 0x0101_0101_0101_0101);
                    imul_rr(&mut self.code, true, RAX, RDX);
                    shift_imm(&mut self.code, Shift::Shr, true, RAX, 56);
                } else {
                    mov_rr(&mut self.code, false, RCX, RAX);
                    shift_imm(&mut self.code, Shift::Shr, false, RCX, 1);
                    alu_ri(&mut self.code, Alu::And, false, RCX, 0x5555_5555);
                    alu_rr(&mut self.code, Alu::Sub, false, RAX, RCX);

                    mov_rr(&mut self.code, false, RCX, RAX);
                    shift_imm(&mut self.code, Shift::Shr, false, RCX, 2);
                    alu_ri(&mut self.code, Alu::And, false, RAX, 0x3333_3333);
                    alu_ri(&mut self.code, Alu::And, false, RCX, 0x3333_3333);
                    alu_rr(&mut self.code, Alu::Add, false, RAX, RCX);

                    mov_rr(&mut self.code, false, RCX, RAX);
                    shift_imm(&mut self.code, Shift::Shr, false, RCX, 4);
                    alu_rr(&mut self.code, Alu::Add, false, RAX, RCX);
                    alu_ri(&mut self.code, Alu::And, false, RAX, 0x0F0F_0F0F);
                    imul_rri(&mut self.code, false, RAX, RAX, 0x0101_0101);
                    shift_imm(&mut self.code, Shift::Shr, false, RAX, 24);
                }
            }
            BitOp::SwapBytes => {
                match bits {
                    8 => self.extend_abi(ty, RAX),
                    16 => { shift16_imm(&mut self.code, Shift::Rol, RAX, 8); self.extend_abi(ty, RAX); }
                    32 => bswap(&mut self.code, false, RAX),
                    64 => bswap(&mut self.code, true, RAX),
                    _ => unreachable!(),
                }
            }
            BitOp::ReverseBits => {
                if x {
                    for (mask_lo, sh) in [
                        (0x5555_5555_5555_5555u64, 1u8),
                        (0x3333_3333_3333_3333u64, 2u8),
                        (0x0F0F_0F0F_0F0F_0F0Fu64, 4u8),
                    ] {
                        mov_imm64(&mut self.code, RDX, mask_lo);
                        mov_rr(&mut self.code, true, RCX, RAX);
                        shift_imm(&mut self.code, Shift::Shr, true, RCX, sh);
                        alu_rr(&mut self.code, Alu::And, true, RCX, RDX);
                        alu_rr(&mut self.code, Alu::And, true, RAX, RDX);
                        shift_imm(&mut self.code, Shift::Shl, true, RAX, sh);
                        alu_rr(&mut self.code, Alu::Or, true, RAX, RCX);
                    }
                    bswap(&mut self.code, true, RAX);
                } else {
                    for (mask_lo, sh) in [
                        (0x5555_5555i32, 1u8),
                        (0x3333_3333i32, 2u8),
                        (0x0F0F_0F0Fi32, 4u8),
                    ] {
                        mov_rr(&mut self.code, false, RCX, RAX);
                        shift_imm(&mut self.code, Shift::Shr, false, RCX, sh);
                        alu_ri(&mut self.code, Alu::And, false, RCX, mask_lo);
                        alu_ri(&mut self.code, Alu::And, false, RAX, mask_lo);
                        shift_imm(&mut self.code, Shift::Shl, false, RAX, sh);
                        alu_rr(&mut self.code, Alu::Or, false, RAX, RCX);
                    }
                    bswap(&mut self.code, false, RAX);
                    if bits < 32 {
                        shift_imm(&mut self.code, Shift::Shr, false, RAX, (32 - bits) as u8);
                        self.extend_abi(ty, RAX);
                    }
                }
            }
        }
        self.store_int(i, RAX);
    }

    fn emit_call_args(&mut self, f: &IrFn, args: &[Value]) {
        let mut ni = 0usize;
        let mut nf = 0usize;
        // Pass 1: stack args (7th+ integer args) so we can use RAX freely before loading GPRs.
        let mut int_idx = 0usize;
        for &v in args {
            let ty = self.val_ty(f, v);
            if !ty.is_float() {
                if int_idx >= 6 {
                    self.load_int(RAX, v);
                    mov_mr(&mut self.code, true, Mem::base(RSP, ((int_idx - 6) * 8) as i32), RAX);
                }
                int_idx += 1;
            }
        }
        // Pass 2: register args (GPR 0..6 and XMM 0..8).
        for &v in args {
            let ty = self.val_ty(f, v);
            if ty.is_float() {
                self.load_fp(nf as u8, ty, v);
                nf += 1;
            } else {
                if ni < 6 {
                    self.load_int(INT_ARG_REGS[ni], v);
                }
                ni += 1;
            }
        }
    }

    fn store_call_ret(&mut self, i: u32, ret: Ty) {
        if ret == Ty::Unit { return; }
        if ret.is_float() {
            self.store_fp(i, ret, XMM0);
        } else {
            self.store_int(i, RAX);
        }
    }

    fn emit_atomic(&mut self, f: &IrFn, i: u32, op: AtomicOp, ty: Ty, args: &[Value]) {
        // Check static vs dynamic ordering: Pon IR passes order(s) as the trailing arg(s).
        let (order, failure) = match op {
            AtomicOp::Fence | AtomicOp::CompilerFence => {
                let ord = self.const_order(f, args[0]);
                (ord, 0)
            }
            AtomicOp::CompareExchange => {
                self.load_int(RDI, args[0]);
                self.load_int(RSI, args[1]);
                self.load_int(RDX, args[2]);
                let ord = self.const_order(f, args[3]);
                let fail = self.const_order(f, args[4]);
                (ord, fail)
            }
            AtomicOp::Load => {
                self.load_int(RDI, args[0]);
                (self.const_order(f, args[1]), 0)
            }
            _ => {
                self.load_int(RDI, args[0]);
                self.load_int(RSI, args[1]);
                (self.const_order(f, args[2]), 0)
            }
        };
        atomic::emit(&mut self.code, op, ty, order, failure);
        let ret = op.ret(ty);
        if ret != Ty::Unit {
            self.store_int(i, RAX);
        }
    }

    fn const_order(&self, f: &IrFn, v: Value) -> u64 {
        match f.insts[v.0 as usize] {
            Inst::Const { bits, .. } => bits,
            // Dynamic ordering has already been validated by stdlib; strengthen safely to SeqCst (4).
            _ => 4,
        }
    }

    fn emit_term(&mut self, f: &IrFn, term: &Term) {
        match term {
            Term::Jump(target) => {
                let at = jmp_rel32(&mut self.code, 0);
                self.block_fixups.push((at, *target));
            }
            Term::Branch { cond, then, els } => {
                self.load_int(RAX, *cond);
                test8_rr(&mut self.code, RAX, RAX);
                let j_then = jcc_rel32(&mut self.code, Cc::NE, 0);
                self.block_fixups.push((j_then, *then));
                let j_els = jmp_rel32(&mut self.code, 0);
                self.block_fixups.push((j_els, *els));
            }
            Term::Return(v) => {
                if let Some(v) = v {
                    if f.ret.is_float() {
                        self.load_fp(XMM0, f.ret, *v);
                    } else {
                        self.load_int(RAX, *v);
                    }
                }
                let at = jmp_rel32(&mut self.code, 0);
                self.ret_jumps.push(at);
            }
            Term::Panic { msg, pos } => {
                let id = self.intern_str(f.strs[*msg as usize].as_bytes());
                self.addr(RDI, Target::Str(id));
                self.emit_position(*pos);
                let at = jmp_rel32(&mut self.code, 0);
                self.panic_jumps.push(at);
            }
            Term::Unreachable => ud2(&mut self.code),
        }
    }

    fn emit_position(&mut self, pos: Pos) {
        if pos == Pos::CALLER {
            mov_rm(&mut self.code, true, R10, Mem::base(RBP, 8));
            mov_rm(&mut self.code, true, R11, Mem::base(RBP, 0));
            self.call(Target::Runtime(Runtime::FindCaller));
        } else {
            mov_imm32(&mut self.code, false, RSI, pos.line as i32);
            mov_imm32(&mut self.code, false, RDX, pos.col as i32);
        }
    }

    fn emit_stubs(&mut self, _f: &IrFn) {
        // Overflow / div-zero trap stubs -> shared Runtime::Panic tail.
        let stubs = std::mem::take(&mut self.trap_stubs);
        for s in stubs {
            let here = self.here();
            for j in s.jumps { patch_rel32(&mut self.code, j, here); }
            mov_imm32(&mut self.code, false, RDI, s.trap as i32);
            self.emit_position(s.pos);
            let at = jmp_rel32(&mut self.code, 0);
            self.panic_jumps.push(at);
        }
        if !self.panic_jumps.is_empty() {
            let tail = self.here();
            for j in std::mem::take(&mut self.panic_jumps) { patch_rel32(&mut self.code, j, tail); }
            self.addr(RCX, Target::FnLine);
            self.call(Target::Runtime(Runtime::Panic));
            ud2(&mut self.code);
        }
        // Bounds stubs -> shared Runtime::PanicBounds tail.
        let bstubs = std::mem::take(&mut self.bounds_stubs);
        for s in bstubs {
            let here = self.here();
            patch_rel32(&mut self.code, s.jump, here);
            let _ = (s.index, s.len);
            mov_rm(&mut self.code, true, RDI, Mem::base(RBP, s.index_off));
            mov_rm(&mut self.code, true, R8, Mem::base(RBP, s.len_off));
            self.emit_position(s.pos);
            let at = jmp_rel32(&mut self.code, 0);
            self.bounds_jumps.push(at);
        }
        if !self.bounds_jumps.is_empty() {
            let tail = self.here();
            for j in std::mem::take(&mut self.bounds_jumps) { patch_rel32(&mut self.code, j, tail); }
            self.addr(RCX, Target::FnLine);
            self.call(Target::Runtime(Runtime::PanicBounds));
            ud2(&mut self.code);
        }
        if !self.panic_bytes_jumps.is_empty() {
            let tail = self.here();
            for j in std::mem::take(&mut self.panic_bytes_jumps) { patch_rel32(&mut self.code, j, tail); }
            self.addr(RCX, Target::FnLine);
            self.call(Target::Runtime(Runtime::PanicBytes));
            ud2(&mut self.code);
        }
    }
}

fn visit_inst_uses(inst: &Inst, mut f: impl FnMut(Value)) {
    match inst {
        Inst::Const { .. } | Inst::Checked | Inst::Get(_) | Inst::FnAddr(_)
        | Inst::SlotAddr(_) | Inst::StrAddr(_) | Inst::TableAddr(_) | Inst::PrintStr(_) => {}
        Inst::Set(_, v) | Inst::Not { a: v, .. } | Inst::Neg { a: v, .. }
        | Inst::Cast { a: v, .. } | Inst::Float { a: v, .. } | Inst::Bit { a: v, .. }
        | Inst::Load { addr: v, .. } | Inst::PrintVal { a: v, .. } | Inst::PrintFixed { a: v, .. } => f(*v),
        Inst::Bin { a, b, .. } | Inst::Cmp { a, b, .. } | Inst::Rotate { a, b, .. }
        | Inst::MulHi { a, b, .. } | Inst::Store { addr: a, a: b, .. }
        | Inst::Copy { to: a, from: b, .. } | Inst::Bounds { index: a, len: b, .. }
        | Inst::PrintBytes { addr: a, len: b } | Inst::Format { a, buf: b, .. }
        | Inst::FormatFixed { a, buf: b, .. } | Inst::PanicBytes { addr: a, len: b, .. } => {
            f(*a);
            f(*b);
        }
        Inst::Fma { a, b, c, .. } => { f(*a); f(*b); f(*c); }
        Inst::Call { args, .. } | Inst::CallAt { args, .. } => {
            for v in args.iter() { f(*v); }
        }
        Inst::CallC { args, .. } | Inst::Atomic { args, .. } => {
            for v in args { f(*v); }
        }
    }
}
