//! Bridges between the System V convention of Pon and Windows x64.
use super::*;

pub(super) fn shim(c: CFn) -> Option<CompiledFn> {
    let mut a = XAsm::default();
    let synch = |name| WinFn { dll: Dll::Synch, name };
    match c {
        CFn::KeyGet => return Some(convert(kernel("TlsGetValue"), c.sig().0)),
        CFn::KeySet => return Some(convert(kernel("TlsSetValue"), c.sig().0)),
        CFn::Yield => return Some(convert(kernel("SwitchToThread"), c.sig().0)),
        CFn::Sysconf => return Some(convert(kernel("GetActiveProcessorCount"), c.sig().0)),
        // The Unix thread attribute slots are unused here. The first is
        // the callback, separate so its unwind information has its own range.
        CFn::ThreadAttrInit => return Some(entry()),
        CFn::Stderr => return Some(state(STDERR)),
        CFn::AtExit => {
            a.addr(RAX, Target::Argv);
            mov_mr(a.buf(), true, Mem::base(RAX, TLS_EXIT), RDI);
            alu_rr(a.buf(), Alu::Xor, false, RAX, RAX);
            ret(a.buf());
            return Some(a.0)
        }
        _ => {}
    }
    alu_ri(a.buf(), Alu::Sub, true, RSP, 56);
    match c {
        CFn::ThreadCreate => {
            // rdi = &handle, rsi = reserve, rdx = entry, rcx = argument.
            // The child's private block is still unshared here.
            mov_rm(a.buf(), true, RAX, Mem::base(RCX, -8));
            mov_mr(a.buf(), true, Mem::base(RAX, 64), RDX);
            mov_rr(a.buf(), true, R9, RCX);
            a.addr(R8, Target::Import(Import::C(CFn::ThreadAttrInit)));
            mov_rr(a.buf(), true, RDX, RSI);
            alu_rr(a.buf(), Alu::Xor, false, RCX, RCX);
            mov_mi(a.buf(), true, Mem::base(RSP, 32), 0x10000);
            mov_mi(a.buf(), true, Mem::base(RSP, 40), 0);
            call(&mut a, kernel("CreateThread"));
            mov_mr(a.buf(), true, Mem::base(RDI, 0), RAX);
            test_rr(a.buf(), true, RAX, RAX);
            let failed = a.skip_jcc(Cc::E);
            alu_rr(a.buf(), Alu::Xor, false, RAX, RAX);
            let done = a.skip_jmp();
            a.land(failed);
            call(&mut a, kernel("GetLastError"));
            a.land(done);
        }
        CFn::ThreadNumber => {
            call(&mut a, kernel("GetCurrentThreadId"));
            mov_mr(a.buf(), true, Mem::base(RSI, 0), RAX);
        }
        CFn::ThreadName => {
            mov_imm32(a.buf(), true, RCX, -2);
            mov_rr(a.buf(), true, RDX, RDI);
            call(&mut a, kernel("SetThreadDescription"));
        }
        CFn::KeyCreate => {
            call(&mut a, kernel("TlsAlloc"));
            mov_mr(a.buf(), false, Mem::base(RDI, 0), RAX);
            alu_ri(a.buf(), Alu::Cmp, false, RAX, -1);
            let fail = a.skip_jcc(Cc::E);
            alu_rr(a.buf(), Alu::Xor, false, RAX, RAX);
            a.land(fail);
        }
        CFn::WaitOn => {
            mov_mr(a.buf(), false, Mem::base(RSP, 32), RDX);
            mov_rr(a.buf(), false, R9, RCX);
            mov_imm32(a.buf(), false, R8, 4);
            lea(a.buf(), true, RDX, Mem::base(RSP, 32));
            mov_rr(a.buf(), true, RCX, RSI);
            call(&mut a, synch("WaitOnAddress"));
        }
        CFn::WakeOn => {
            mov_rr(a.buf(), true, RCX, RSI);
            test_rr(a.buf(), false, RDI, RDI);
            let all = a.skip_jcc(Cc::NE);
            call(&mut a, synch("WakeByAddressSingle"));
            let done = a.skip_jmp();
            a.land(all);
            call(&mut a, synch("WakeByAddressAll"));
            a.land(done);
        }
        CFn::Flock | CFn::Funlock => {
            a.addr(RCX, Target::Argv);
            imul_rri(a.buf(), true, RAX, RDI, LOCK);
            alu_rr(a.buf(), Alu::Add, true, RCX, RAX);
            alu_ri(a.buf(), Alu::Add, true, RCX, LOCKS - LOCK);
            call(&mut a, kernel(if c == CFn::Flock { "EnterCriticalSection" } else { "LeaveCriticalSection" }));
        }
        _ => return None,
    }
    alu_ri(a.buf(), Alu::Add, true, RSP, 56);
    ret(a.buf());
    Some(a.0)
}

fn entry() -> CompiledFn {
    let mut a = XAsm::default();
    // Keep in step with the UWOP_SAVE_XMM128 records in pe::frames.
    push(a.buf(), RDI);
    push(a.buf(), RSI);
    alu_ri(a.buf(), Alu::Sub, true, RSP, 216);
    for r in 6..16 { movdqu_mr(a.buf(), Mem::base(RSP, 48 + (r - 6) as i32 * 16), r); }
    mov_rr(a.buf(), true, RDI, RCX);
    mov_mi(a.buf(), false, Mem::base(RSP, 40), 0x5000);
    lea(a.buf(), true, RCX, Mem::base(RSP, 40));
    call(&mut a, kernel("SetThreadStackGuarantee"));
    mov_rm(a.buf(), true, RAX, Mem::base(RDI, -8));
    call_mem(a.buf(), Mem::base(RAX, 64));
    for r in 6..16 { movdqu_rm(a.buf(), r, Mem::base(RSP, 48 + (r - 6) as i32 * 16)); }
    alu_ri(a.buf(), Alu::Add, true, RSP, 216);
    pop(a.buf(), RSI);
    pop(a.buf(), RDI);
    ret(a.buf());
    a.0
}
