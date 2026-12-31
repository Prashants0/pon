//! From crates/tovi_codegen/tests/common/load.rs, plus `FnLineOf`.
//! Lays compiled functions out in executable memory and calls them.
//!
//! With hooks, the functions that print or panic are replaced by code that
//! records what happened, and every call overwrites all registers it may.
use tovi_ir::*;
use std::collections::HashMap;
use std::ffi::{CStr, c_char, c_int, c_void};
use std::sync::{Mutex, MutexGuard};

/// Callee taking one u64 and returning 3x + 1.
pub const CLOBBER1: u32 = 1_000_001;
/// Callee taking eight u64 and returning a hash of them.
pub const CLOBBER8: u32 = 1_000_002;
/// Callee taking one F64 and returning 1.5x + 1.
pub const CLOBBER_F: u32 = 1_000_004;
/// Callee taking eight F64 and eight i64 in turns and returning an F64 made of them.
pub const CLOBBER_MIX: u32 = 1_000_005;

pub fn fn_line(sym: SymId) -> u32 { sym.0 * 1000 + 17 }
/// What `Target::FnLine` is the address of, and the name of the file right behind it.
fn fn_place(sym: SymId) -> Vec<u8> { [&fn_line(sym).to_le_bytes()[..], &8u32.to_le_bytes(), b"dir/test file.tovi\0"].concat() }

unsafe extern "C" {
    fn mmap(addr: *mut c_void, len: usize, prot: c_int, flags: c_int, fd: c_int, off: i64) -> *mut c_void;
    fn munmap(addr: *mut c_void, len: usize) -> c_int;
    fn mprotect(addr: *mut c_void, len: usize, prot: c_int) -> c_int;
    #[cfg(target_os = "macos")]
    fn sys_icache_invalidate(addr: *mut c_void, len: usize);

    fn tovi_emit_test_enter(f: *const c_void, args: *const u64) -> Outcome;
    fn tovi_emit_test_panic();
    fn tovi_emit_test_printf();
    fn tovi_emit_test_clobber1();
    fn tovi_emit_test_clobber8();
    fn tovi_emit_test_clobber_f();
    fn tovi_emit_test_clobber_mix();
    fn tovi_emit_test_bounds();
    fn tovi_emit_test_panic_bytes();
    fn tovi_emit_test_exit();
    fn tovi_emit_test_write();
    fn tovi_emit_test_print_f64();
    fn tovi_emit_test_fwrite();
    fn tovi_emit_test_c();
    fn tovi_emit_test_stdout();
}
unsafe extern "C" {
    #[cfg(target_os = "linux")]
    fn dlopen(name: *const c_char, flags: c_int) -> *mut c_void;
    fn dlsym(lib: *mut c_void, name: *const c_char) -> *mut c_void;
}

unsafe fn icache_invalidate(start: *mut c_void, len: usize) {
    #[cfg(target_os = "macos")]
    unsafe { sys_icache_invalidate(start, len); }
    #[cfg(all(target_os = "linux", target_arch = "aarch64"))]
    unsafe {
        let mut ctr: u64;
        std::arch::asm!("mrs {}, ctr_el0", out(reg) ctr, options(nomem, nostack, preserves_flags));
        let (dline, iline) = (4usize << ((ctr >> 16) & 0xf), 4usize << (ctr & 0xf));
        let (s, e) = (start as usize, start as usize + len);
        let mut a = s & !(dline - 1);
        while a < e { std::arch::asm!("dc cvau, {}", in(reg) a, options(nostack, preserves_flags)); a += dline; }
        std::arch::asm!("dsb ish", options(nostack, preserves_flags));
        let mut a = s & !(iline - 1);
        while a < e { std::arch::asm!("ic ivau, {}", in(reg) a, options(nostack, preserves_flags)); a += iline; }
        std::arch::asm!("dsb ish", "isb", options(nostack, preserves_flags));
    }
}

/// status 0: returned. 1: panicked, see TRAP. 2: broke a callee-saved register or sp.
/// 3: failed a bounds check. 4: panicked with MESSAGE. 5: called exit.
#[repr(C)]
struct Outcome { value: u64, status: u64 }

#[unsafe(no_mangle)]
static mut TOVI_EMIT_TEST_SP: u64 = 0;
#[unsafe(no_mangle)]
static mut TOVI_EMIT_TEST_TRAP: [u64; 5] = [0; 5];
/// What the function left in d0.
#[unsafe(no_mangle)]
static mut TOVI_EMIT_TEST_D0: u64 = 0;
static mut OUTPUT: Vec<u8> = Vec::new();
static mut ERRORS: Vec<u8> = Vec::new();
static mut MESSAGE: Vec<u8> = Vec::new();
/// The hooks use global state, so only one test may run code at a time.
static LOCK: Mutex<()> = Mutex::new(());

#[cfg(target_os = "macos")]
std::arch::global_asm!(
    r#"
.text
.p2align 2
.macro CLOBBER_FLOATS
    .irp n, 0, 1, 2, 3, 4, 5, 6, 7, 16, 17, 18, 19, 20, 21, 22, 23, 24, 25, 26, 27, 28, 29, 30, 31
    mov x9, #0x5000 + \n
    fmov d\n, x9
    .endr
.endm
.globl _tovi_emit_test_enter
_tovi_emit_test_enter:
    stp x29, x30, [sp, #-96]!
    mov x29, sp
    stp x19, x20, [sp, #16]
    stp x21, x22, [sp, #32]
    stp x23, x24, [sp, #48]
    stp x25, x26, [sp, #64]
    stp x27, x28, [sp, #80]
    stp d8, d9, [sp, #-64]!
    stp d10, d11, [sp, #16]
    stp d12, d13, [sp, #32]
    stp d14, d15, [sp, #48]
    adrp x9, _TOVI_EMIT_TEST_SP@PAGE
    mov x10, sp
    str x10, [x9, _TOVI_EMIT_TEST_SP@PAGEOFF]
    mov x16, x0
    mov x17, x1
    mov x19, #0x1919
    mov x20, #0x2020
    mov x21, #0x2121
    mov x22, #0x2222
    mov x23, #0x2323
    mov x24, #0x2424
    mov x25, #0x2525
    mov x26, #0x2626
    mov x27, #0x2727
    mov x28, #0x2828
    .irp n, 8, 9, 10, 11, 12, 13, 14, 15
    mov x0, #0x4000 + \n
    fmov d\n, x0
    .endr
    CLOBBER_FLOATS
    ldp d0, d1, [x17, #64]
    ldp d2, d3, [x17, #80]
    ldp d4, d5, [x17, #96]
    ldp d6, d7, [x17, #112]
    ldp x0, x1, [x17]
    ldp x2, x3, [x17, #16]
    ldp x4, x5, [x17, #32]
    ldp x6, x7, [x17, #48]
    movn x8, #1
    movn x9, #2
    movn x10, #3
    movn x11, #4
    movn x12, #5
    movn x13, #6
    movn x14, #7
    movn x15, #8
    blr x16
    mov x1, #2
    adrp x9, _TOVI_EMIT_TEST_D0@PAGE
    str d0, [x9, _TOVI_EMIT_TEST_D0@PAGEOFF]
    add x9, sp, #64
    cmp x9, x29
    b.ne 2f
    .irp n, 8, 9, 10, 11, 12, 13, 14, 15
    mov x9, #0x4000 + \n
    fmov x10, d\n
    cmp x9, x10
    b.ne 2f
    .endr
    adrp x9, _TOVI_EMIT_TEST_SP@PAGE
    ldr x9, [x9, _TOVI_EMIT_TEST_SP@PAGEOFF]
    add x9, x9, #64
    cmp x9, x29
    b.ne 2f
    mov x9, #0x1919
    cmp x19, x9
    b.ne 2f
    mov x9, #0x2020
    cmp x20, x9
    b.ne 2f
    mov x9, #0x2121
    cmp x21, x9
    b.ne 2f
    mov x9, #0x2222
    cmp x22, x9
    b.ne 2f
    mov x9, #0x2323
    cmp x23, x9
    b.ne 2f
    mov x9, #0x2424
    cmp x24, x9
    b.ne 2f
    mov x9, #0x2525
    cmp x25, x9
    b.ne 2f
    mov x9, #0x2626
    cmp x26, x9
    b.ne 2f
    mov x9, #0x2727
    cmp x27, x9
    b.ne 2f
    mov x9, #0x2828
    cmp x28, x9
    b.ne 2f
    mov x1, #0
2:  adrp x9, _TOVI_EMIT_TEST_SP@PAGE
    ldr x9, [x9, _TOVI_EMIT_TEST_SP@PAGEOFF]
    mov sp, x9
    ldp d10, d11, [sp, #16]
    ldp d12, d13, [sp, #32]
    ldp d14, d15, [sp, #48]
    ldp d8, d9, [sp], #64
    ldp x19, x20, [sp, #16]
    ldp x21, x22, [sp, #32]
    ldp x23, x24, [sp, #48]
    ldp x25, x26, [sp, #64]
    ldp x27, x28, [sp, #80]
    ldp x29, x30, [sp], #96
    ret

.globl _tovi_emit_test_panic
_tovi_emit_test_panic:
    ldr x9, [sp]            // faults if sp is misaligned
    adrp x9, _TOVI_EMIT_TEST_TRAP@PAGE
    add x9, x9, _TOVI_EMIT_TEST_TRAP@PAGEOFF
    stp x0, x1, [x9]
    stp x2, x3, [x9, #16]
    mov x1, #1
    b 2b
.globl _tovi_emit_test_panic_bytes
_tovi_emit_test_panic_bytes:
    ldr x9, [sp]
    adrp x9, _TOVI_EMIT_TEST_TRAP@PAGE
    add x9, x9, _TOVI_EMIT_TEST_TRAP@PAGEOFF
    stp x0, x1, [x9]
    stp x2, x3, [x9, #16]
    // The message may lie in the frame, which is about to go.
    mov x0, x4
    mov x1, x5
    bl _tovi_emit_test_message
    mov x1, #4
    b 2b

.globl _tovi_emit_test_exit
_tovi_emit_test_exit:
    ldr x9, [sp]
    mov x1, #5
    b 2b

.globl _tovi_emit_test_bounds
_tovi_emit_test_bounds:
    ldr x9, [sp]
    adrp x9, _TOVI_EMIT_TEST_TRAP@PAGE
    add x9, x9, _TOVI_EMIT_TEST_TRAP@PAGEOFF
    stp x0, x1, [x9]
    stp x2, x3, [x9, #16]
    str x4, [x9, #32]
    mov x1, #3
    b 2b

.macro CLOBBER_ALL
    fmov x10, d0
    CLOBBER_FLOATS
    fmov d0, x10
    movn x1, #11
    movn x2, #12
    movn x3, #13
    movn x4, #14
    movn x5, #15
    movn x6, #16
    movn x7, #17
    movn x8, #18
    movn x9, #19
    movn x10, #20
    movn x11, #21
    movn x12, #22
    movn x13, #23
    movn x14, #24
    movn x15, #25
    movn x16, #26
    movn x17, #27
    cmp x1, x2
.endm

.globl _tovi_emit_test_printf
_tovi_emit_test_printf:
    stp x29, x30, [sp, #-16]!
    mov x29, sp
    add x1, sp, #16
    ldr x2, [sp]
    bl _tovi_emit_test_format
    mov x0, #0
    fmov d0, x0
    CLOBBER_ALL
    ldp x29, x30, [sp], #16
    ret

.globl _tovi_emit_test_print_f64
_tovi_emit_test_print_f64:
    stp x29, x30, [sp, #-16]!
    mov x29, sp
    bl _tovi_emit_test_number
    movn x0, #10
    fmov d0, x0
    CLOBBER_ALL
    ldp x29, x30, [sp], #16
    ret

.globl _tovi_emit_test_write
_tovi_emit_test_write:
    stp x29, x30, [sp, #-16]!
    mov x29, sp
    bl _tovi_emit_test_error
    CLOBBER_ALL
    ldp x29, x30, [sp], #16
    ret

.globl _tovi_emit_test_fwrite
_tovi_emit_test_fwrite:
    stp x29, x30, [sp, #-16]!
    mov x29, sp
    bl _tovi_emit_test_bytes
    fmov d0, x0
    CLOBBER_ALL
    ldp x29, x30, [sp], #16
    ret

// Calls the function in x16.
.globl _tovi_emit_test_c
_tovi_emit_test_c:
    stp x29, x30, [sp, #-16]!
    mov x29, sp
    blr x16
    CLOBBER_ALL
    ldp x29, x30, [sp], #16
    ret

.globl _tovi_emit_test_stdout
_tovi_emit_test_stdout:
    adrp x0, ___stdoutp@GOTPAGE
    ldr x0, [x0, ___stdoutp@GOTPAGEOFF]
    ret

.globl _tovi_emit_test_clobber_f
_tovi_emit_test_clobber_f:
    ldr x9, [sp]
    fmov d1, #1.5
    fmul d0, d0, d1
    fmov d1, #1.0
    fadd d0, d0, d1
    movn x0, #33
    CLOBBER_ALL
    ret

.globl _tovi_emit_test_clobber_mix
_tovi_emit_test_clobber_mix:
    ldr x9, [sp]
    fmov d16, #1.5
    scvtf d17, x0
    fadd d0, d0, d17
    .irp n, 1, 2, 3, 4, 5, 6, 7
    fmul d0, d0, d16
    fadd d0, d0, d\n
    scvtf d17, x\n
    fadd d0, d0, d17
    .endr
    movn x0, #33
    CLOBBER_ALL
    ret

.globl _tovi_emit_test_clobber1
_tovi_emit_test_clobber1:
    ldr x9, [sp]
    add x0, x0, x0, lsl #1
    add x0, x0, #1
    fmov d0, x0
    CLOBBER_ALL
    ret

.globl _tovi_emit_test_clobber8
_tovi_emit_test_clobber8:
    ldr x9, [sp]
    mov x9, #31
    madd x0, x0, x9, x1
    madd x0, x0, x9, x2
    madd x0, x0, x9, x3
    madd x0, x0, x9, x4
    madd x0, x0, x9, x5
    madd x0, x0, x9, x6
    madd x0, x0, x9, x7
    fmov d0, x0
    CLOBBER_ALL
    ret
"#
);

#[cfg(target_os = "linux")]
std::arch::global_asm!(
    r#"
.text
.p2align 2
.macro CLOBBER_FLOATS
    .irp n, 0, 1, 2, 3, 4, 5, 6, 7, 16, 17, 18, 19, 20, 21, 22, 23, 24, 25, 26, 27, 28, 29, 30, 31
    mov x9, #0x5000 + \n
    fmov d\n, x9
    .endr
.endm
.globl tovi_emit_test_enter
tovi_emit_test_enter:
    stp x29, x30, [sp, #-96]!
    mov x29, sp
    stp x19, x20, [sp, #16]
    stp x21, x22, [sp, #32]
    stp x23, x24, [sp, #48]
    stp x25, x26, [sp, #64]
    stp x27, x28, [sp, #80]
    stp d8, d9, [sp, #-64]!
    stp d10, d11, [sp, #16]
    stp d12, d13, [sp, #32]
    stp d14, d15, [sp, #48]
    adrp x9, TOVI_EMIT_TEST_SP
    mov x10, sp
    str x10, [x9, :lo12:TOVI_EMIT_TEST_SP]
    mov x16, x0
    mov x17, x1
    mov x19, #0x1919
    mov x20, #0x2020
    mov x21, #0x2121
    mov x22, #0x2222
    mov x23, #0x2323
    mov x24, #0x2424
    mov x25, #0x2525
    mov x26, #0x2626
    mov x27, #0x2727
    mov x28, #0x2828
    .irp n, 8, 9, 10, 11, 12, 13, 14, 15
    mov x0, #0x4000 + \n
    fmov d\n, x0
    .endr
    CLOBBER_FLOATS
    ldp d0, d1, [x17, #64]
    ldp d2, d3, [x17, #80]
    ldp d4, d5, [x17, #96]
    ldp d6, d7, [x17, #112]
    ldp x0, x1, [x17]
    ldp x2, x3, [x17, #16]
    ldp x4, x5, [x17, #32]
    ldp x6, x7, [x17, #48]
    movn x8, #1
    movn x9, #2
    movn x10, #3
    movn x11, #4
    movn x12, #5
    movn x13, #6
    movn x14, #7
    movn x15, #8
    blr x16
    mov x1, #2
    adrp x9, TOVI_EMIT_TEST_D0
    str d0, [x9, :lo12:TOVI_EMIT_TEST_D0]
    add x9, sp, #64
    cmp x9, x29
    b.ne 2f
    .irp n, 8, 9, 10, 11, 12, 13, 14, 15
    mov x9, #0x4000 + \n
    fmov x10, d\n
    cmp x9, x10
    b.ne 2f
    .endr
    adrp x9, TOVI_EMIT_TEST_SP
    ldr x9, [x9, :lo12:TOVI_EMIT_TEST_SP]
    add x9, x9, #64
    cmp x9, x29
    b.ne 2f
    mov x9, #0x1919
    cmp x19, x9
    b.ne 2f
    mov x9, #0x2020
    cmp x20, x9
    b.ne 2f
    mov x9, #0x2121
    cmp x21, x9
    b.ne 2f
    mov x9, #0x2222
    cmp x22, x9
    b.ne 2f
    mov x9, #0x2323
    cmp x23, x9
    b.ne 2f
    mov x9, #0x2424
    cmp x24, x9
    b.ne 2f
    mov x9, #0x2525
    cmp x25, x9
    b.ne 2f
    mov x9, #0x2626
    cmp x26, x9
    b.ne 2f
    mov x9, #0x2727
    cmp x27, x9
    b.ne 2f
    mov x9, #0x2828
    cmp x28, x9
    b.ne 2f
    mov x1, #0
2:  adrp x9, TOVI_EMIT_TEST_SP
    ldr x9, [x9, :lo12:TOVI_EMIT_TEST_SP]
    mov sp, x9
    ldp d10, d11, [sp, #16]
    ldp d12, d13, [sp, #32]
    ldp d14, d15, [sp, #48]
    ldp d8, d9, [sp], #64
    ldp x19, x20, [sp, #16]
    ldp x21, x22, [sp, #32]
    ldp x23, x24, [sp, #48]
    ldp x25, x26, [sp, #64]
    ldp x27, x28, [sp, #80]
    ldp x29, x30, [sp], #96
    ret

.globl tovi_emit_test_panic
tovi_emit_test_panic:
    ldr x9, [sp]
    adrp x9, TOVI_EMIT_TEST_TRAP
    add x9, x9, :lo12:TOVI_EMIT_TEST_TRAP
    stp x0, x1, [x9]
    stp x2, x3, [x9, #16]
    mov x1, #1
    b 2b

.globl tovi_emit_test_panic_bytes
tovi_emit_test_panic_bytes:
    ldr x9, [sp]
    adrp x9, TOVI_EMIT_TEST_TRAP
    add x9, x9, :lo12:TOVI_EMIT_TEST_TRAP
    stp x0, x1, [x9]
    stp x2, x3, [x9, #16]
    mov x0, x4
    mov x1, x5
    bl tovi_emit_test_message
    mov x1, #4
    b 2b

.globl tovi_emit_test_exit
tovi_emit_test_exit:
    ldr x9, [sp]
    mov x1, #5
    b 2b

.globl tovi_emit_test_bounds
tovi_emit_test_bounds:
    ldr x9, [sp]
    adrp x9, TOVI_EMIT_TEST_TRAP
    add x9, x9, :lo12:TOVI_EMIT_TEST_TRAP
    stp x0, x1, [x9]
    stp x2, x3, [x9, #16]
    str x4, [x9, #32]
    mov x1, #3
    b 2b

.macro CLOBBER_ALL
    fmov x10, d0
    CLOBBER_FLOATS
    fmov d0, x10
    movn x1, #11
    movn x2, #12
    movn x3, #13
    movn x4, #14
    movn x5, #15
    movn x6, #16
    movn x7, #17
    movn x8, #18
    movn x9, #19
    movn x10, #20
    movn x11, #21
    movn x12, #22
    movn x13, #23
    movn x14, #24
    movn x15, #25
    movn x16, #26
    movn x17, #27
    cmp x1, x2
.endm

.globl tovi_emit_test_printf
tovi_emit_test_printf:
    stp x29, x30, [sp, #-80]!
    mov x29, sp
    stp x1, x2, [sp, #16]
    stp x3, x4, [sp, #32]
    stp x5, x6, [sp, #48]
    ldr x9, [sp, #80]
    stp x7, x9, [sp, #64]
    add x1, sp, #16
    ldr x2, [sp]
    fmov x3, d0
    bl tovi_emit_test_format_linux
    mov x0, #0
    fmov d0, x0
    CLOBBER_ALL
    ldp x29, x30, [sp], #80
    ret

.globl tovi_emit_test_print_f64
tovi_emit_test_print_f64:
    stp x29, x30, [sp, #-16]!
    mov x29, sp
    bl tovi_emit_test_number
    movn x0, #10
    fmov d0, x0
    CLOBBER_ALL
    ldp x29, x30, [sp], #16
    ret

.globl tovi_emit_test_write
tovi_emit_test_write:
    stp x29, x30, [sp, #-16]!
    mov x29, sp
    bl tovi_emit_test_error
    CLOBBER_ALL
    ldp x29, x30, [sp], #16
    ret

.globl tovi_emit_test_fwrite
tovi_emit_test_fwrite:
    stp x29, x30, [sp, #-16]!
    mov x29, sp
    bl tovi_emit_test_bytes
    fmov d0, x0
    CLOBBER_ALL
    ldp x29, x30, [sp], #16
    ret

.globl tovi_emit_test_c
tovi_emit_test_c:
    stp x29, x30, [sp, #-16]!
    mov x29, sp
    blr x16
    CLOBBER_ALL
    ldp x29, x30, [sp], #16
    ret

.globl tovi_emit_test_stdout
tovi_emit_test_stdout:
    adrp x0, :got:stdout
    ldr x0, [x0, :got_lo12:stdout]
    ret

.globl tovi_emit_test_clobber_f
tovi_emit_test_clobber_f:
    ldr x9, [sp]
    fmov d1, #1.5
    fmul d0, d0, d1
    fmov d1, #1.0
    fadd d0, d0, d1
    movn x0, #33
    CLOBBER_ALL
    ret

.globl tovi_emit_test_clobber_mix
tovi_emit_test_clobber_mix:
    ldr x9, [sp]
    fmov d16, #1.5
    scvtf d17, x0
    fadd d0, d0, d17
    .irp n, 1, 2, 3, 4, 5, 6, 7
    fmul d0, d0, d16
    fadd d0, d0, d\n
    scvtf d17, x\n
    fadd d0, d0, d17
    .endr
    movn x0, #33
    CLOBBER_ALL
    ret

.globl tovi_emit_test_clobber1
tovi_emit_test_clobber1:
    ldr x9, [sp]
    add x0, x0, x0, lsl #1
    add x0, x0, #1
    fmov d0, x0
    CLOBBER_ALL
    ret

.globl tovi_emit_test_clobber8
tovi_emit_test_clobber8:
    ldr x9, [sp]
    mov x9, #31
    madd x0, x0, x9, x1
    madd x0, x0, x9, x2
    madd x0, x0, x9, x3
    madd x0, x0, x9, x4
    madd x0, x0, x9, x5
    madd x0, x0, x9, x6
    madd x0, x0, x9, x7
    fmov d0, x0
    CLOBBER_ALL
    ret
"#
);

#[cfg(target_os = "linux")]
#[unsafe(no_mangle)]
unsafe extern "C" fn tovi_emit_test_format_linux(fmt: *const c_char, mut args: *const u64, mut frame: *const u64, fp: u64) {
    let first = unsafe { TOVI_EMIT_TEST_SP } + 64;
    while frame as u64 != first {
        let next = unsafe { *frame } as *const u64;
        assert!(next > frame && next as u64 <= first, "broken frame record");
        frame = next;
    }
    let out = unsafe { &mut *(&raw mut OUTPUT) };
    let mut fmt = unsafe { CStr::from_ptr(fmt) }.to_bytes();
    while let Some(at) = fmt.iter().position(|&c| c == b'%') {
        out.extend_from_slice(&fmt[..at]);
        fmt = &fmt[at + 1..];
        if fmt[0] == b'%' { out.push(b'%'); fmt = &fmt[1..]; continue; }
        if fmt[0] == b'.' {
            let end = fmt.iter().position(|&c| c == b'f').unwrap();
            let digits: usize = std::str::from_utf8(&fmt[1..end]).unwrap().parse().unwrap();
            let v = f64::from_bits(fp);
            assert!(!v.is_nan());
            out.extend_from_slice(format!("{v:.digits$}").as_bytes());
            fmt = &fmt[end + 1..];
            continue;
        }
        let v = unsafe { *args };
        args = unsafe { args.add(1) };
        let (len, text) = if fmt.starts_with(b"lld") { (3, (v as i64).to_string()) }
        else if fmt.starts_with(b"llu") { (3, v.to_string()) }
        else if fmt[0] == b'd' { (1, (v as i32).to_string()) }
        else if fmt[0] == b'u' { (1, (v as u32).to_string()) }
        else {
            assert_eq!(fmt[0], b's');
            (1, unsafe { CStr::from_ptr(v as *const c_char) }.to_str().unwrap().to_string())
        };
        out.extend_from_slice(text.as_bytes());
        fmt = &fmt[len..];
    }
    out.extend_from_slice(fmt);
}

#[unsafe(no_mangle)]
extern "C" fn tovi_emit_test_number(v: f64) { unsafe { &mut *(&raw mut OUTPUT) }.extend_from_slice(v.to_string().as_bytes()); }

#[unsafe(no_mangle)]
unsafe extern "C" fn tovi_emit_test_message(at: *const u8, len: usize) {
    unsafe { *(&raw mut MESSAGE) = bytes(at, len).to_vec() };
}

#[unsafe(no_mangle)]
unsafe extern "C" fn tovi_emit_test_error(file: c_int, at: *const u8, len: usize) -> usize {
    assert_eq!(file, 2);
    unsafe { (*(&raw mut ERRORS)).extend_from_slice(bytes(at, len)) };
    len
}

#[unsafe(no_mangle)]
unsafe extern "C" fn tovi_emit_test_bytes(at: *const u8, size: usize, count: usize, file: *mut c_void) -> usize {
    assert_eq!((size, file), (1, unsafe { TEST_STDOUT }));
    unsafe { (*(&raw mut OUTPUT)).extend_from_slice(bytes(at, count)) };
    count
}

/// Stands in for printf: supports what the code generator uses.
#[unsafe(no_mangle)]
unsafe extern "C" fn tovi_emit_test_format(fmt: *const c_char, mut args: *const u64, mut frame: *const u64) {
    // The chain of frame records must lead back to `tovi_emit_test_enter`.
    let first = unsafe { TOVI_EMIT_TEST_SP } + 64;
    while frame as u64 != first {
        let next = unsafe { *frame } as *const u64;
        assert!(next > frame && next as u64 <= first, "broken frame record");
        frame = next;
    }
    let out = unsafe { &mut *(&raw mut OUTPUT) };
    let mut fmt = unsafe { CStr::from_ptr(fmt) }.to_bytes();
    while let Some(at) = fmt.iter().position(|&c| c == b'%') {
        out.extend_from_slice(&fmt[..at]);
        fmt = &fmt[at + 1..];
        if fmt[0] == b'%' {
            out.push(b'%');
            fmt = &fmt[1..];
            continue;
        }
        let v = unsafe { *args };
        args = unsafe { args.add(1) };
        if fmt.starts_with(b".0s") { fmt = &fmt[3..]; continue; }
        if fmt[0] == b'.' {
            let end = fmt.iter().position(|&c| c == b'f').unwrap();
            let digits: usize = std::str::from_utf8(&fmt[1..end]).unwrap().parse().unwrap();
            let v = f64::from_bits(v);
            // C writes a NaN differently.
            assert!(!v.is_nan());
            out.extend_from_slice(format!("{v:.digits$}").as_bytes());
            fmt = &fmt[end + 1..];
            continue;
        }
        let (len, text) = if fmt.starts_with(b"lld") {
            (3, (v as i64).to_string())
        } else if fmt.starts_with(b"llu") {
            (3, v.to_string())
        } else if fmt[0] == b'd' {
            (1, (v as i32).to_string())
        } else if fmt[0] == b'u' {
            (1, (v as u32).to_string())
        } else {
            assert_eq!(fmt[0], b's');
            (1, unsafe { CStr::from_ptr(v as *const c_char) }.to_str().unwrap().to_string())
        };
        out.extend_from_slice(text.as_bytes());
        fmt = &fmt[len..];
    }
    out.extend_from_slice(fmt);
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Ran {
    Value(u64),
    Exit(i32),
    Panic { message: String, line: u32, col: u32 },
    /// A callee-saved register or sp was not restored.
    Broken,
}

pub struct Image {
    base: *mut u8,
    len: usize,
    funcs: HashMap<SymId, usize>,
    start: usize,
    _lock: MutexGuard<'static, ()>,
}

unsafe extern "C" {
    #[cfg_attr(target_os = "macos", link_name = "__stdoutp")]
    #[cfg_attr(target_os = "linux", link_name = "stdout")]
    static TEST_STDOUT: *mut c_void;
}

/// The real function.
fn import(i: Import) -> usize {
    if i == Import::C(CFn::Stdout) { return tovi_emit_test_stdout as *const () as usize; }
    let sym = i.symbol_for(Platform::host());
    if sym.is_empty() { return 0; }
    let raw = if Platform::host().os() == Os::MacOs { &sym[1..] } else { sym };
    let name = std::ffi::CString::new(raw).unwrap();
    #[cfg(target_os = "macos")]
    let at = unsafe { dlsym(-2isize as *mut c_void, name.as_ptr()) };
    #[cfg(target_os = "linux")]
    let at = {
        static LIBM: std::sync::OnceLock<usize> = std::sync::OnceLock::new();
        let libm = *LIBM.get_or_init(|| unsafe { dlopen(c"libm.so.6".as_ptr(), 0x101) } as usize) as *mut c_void;
        let mut p = unsafe { dlsym(std::ptr::null_mut(), name.as_ptr()) };
        if p.is_null() && !libm.is_null() { p = unsafe { dlsym(libm, name.as_ptr()) }; }
        p
    };
    assert!(!at.is_null(), "{i:?}");
    at as usize
}

impl Drop for Image {
    fn drop(&mut self) { unsafe { munmap(self.base.sub(HEAP_SIZE).cast(), self.len) }; }
}

impl Image {
    /// The first function is `main`. `real` uses libSystem and the real panic
    /// routine instead of the hooks.
    pub fn new(funcs: &[(SymId, CompiledFn)], real: bool) -> Image {
        let lock = LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let mut runtime = tovi_codegen::runtime();
        runtime.retain(|(r, _)| !matches!(r, Runtime::FindCaller | Runtime::FindSite));
        let all: Vec<(&CompiledFn, SymId)> =
            funcs.iter().map(|(s, c)| (c, *s)).chain(runtime.iter().map(|(_, c)| (c, SymId(0)))).collect();

        // Code, then veneers (32 bytes apart), then data.
        let mut code_at = vec![];
        let mut at = 0;
        for (c, _) in &all {
            code_at.push(at);
            at += c.code.byte_len();
        }
        let mut image = vec![0u8; at.next_multiple_of(16)];
        let mut veneer = |hook: unsafe extern "C" fn(), to: usize| {
            let at = image.len();
            image.extend(0x5800_0070u32.to_le_bytes()); // ldr x16, .+12
            image.extend(0x5800_0091u32.to_le_bytes()); // ldr x17, .+16
            image.extend(0xD61F_0220u32.to_le_bytes()); // br x17
            image.extend((to as u64).to_le_bytes());
            image.extend((hook as *const () as u64).to_le_bytes());
            image.extend([0; 4]);
            at
        };
        let direct = |to: usize| unsafe { std::mem::transmute::<usize, unsafe extern "C" fn()>(to) };
        // Looked up once, as tests make many images.
        static REAL: std::sync::LazyLock<Vec<usize>> = std::sync::LazyLock::new(|| Import::ALL.iter().map(|&i| import(i)).collect());
        let import_at: Vec<usize> = Import::ALL.iter().map(|&i| match i {
            Import::C(CFn::Stdout) => veneer(tovi_emit_test_stdout, 0),
            Import::Printf if !real => veneer(tovi_emit_test_printf, 0),
            Import::C(CFn::Fwrite) if !real => veneer(tovi_emit_test_fwrite, 0),
            Import::C(CFn::Exit) if !real => veneer(tovi_emit_test_exit, 0),
            Import::C(CFn::Write) if !real => veneer(tovi_emit_test_write, 0),
            Import::Fmod | Import::C(_) if !real => if REAL[i.index()] == 0 { 0 } else { veneer(tovi_emit_test_c, REAL[i.index()]) },
            _ => if REAL[i.index()] == 0 { 0 } else { veneer(direct(REAL[i.index()]), 0) },
        }).collect();
        let runtime_to: Vec<(Runtime, usize)> = [(Runtime::Panic, tovi_emit_test_panic as unsafe extern "C" fn()), (Runtime::PanicBounds, tovi_emit_test_bounds), (Runtime::PanicBytes, tovi_emit_test_panic_bytes), (Runtime::PrintF64, tovi_emit_test_print_f64)]
            .into_iter().filter(|_| !real).map(|(r, hook)| (r, veneer(hook, 0))).collect();
        let runtime_at = |r: Runtime| runtime_to.iter().find(|x| x.0 == r).map(|x| x.1).unwrap_or_else(|| {
            code_at[funcs.len() + runtime.iter().position(|x| x.0 == r).unwrap()]
        });
        let clobbers = [(CLOBBER1, tovi_emit_test_clobber1 as unsafe extern "C" fn()), (CLOBBER8, tovi_emit_test_clobber8), (CLOBBER_F, tovi_emit_test_clobber_f), (CLOBBER_MIX, tovi_emit_test_clobber_mix)]
            .map(|(sym, hook)| (SymId(sym), veneer(hook, 0)));

        let mut by_sym: HashMap<SymId, usize> = funcs.iter().zip(&code_at).map(|((s, _), &a)| (*s, a)).collect();
        by_sym.extend(clobbers);

        // Lines that panics in inlined code refer to.
        let mut lines = HashMap::new();
        for (_, c) in funcs {
            for r in &c.relocs {
                if let Target::FnLineOf(s) = r.target {
                    lines.entry(s).or_insert_with(|| {
                        let at = image.len().next_multiple_of(4);
                        image.resize(at, 0);
                        image.extend(fn_place(s));
                        at
                    });
                }
            }
        }
        let mut writes = vec![];
        for ((c, sym), &code) in all.iter().zip(&code_at) {
            let line = image.len().next_multiple_of(4);
            image.resize(line, 0);
            image.extend(fn_place(*sym));
            let strs: Vec<usize> = c
                .strs
                .iter()
                .map(|s| {
                    let at = image.len();
                    image.extend_from_slice(s);
                    image.push(0);
                    at
                })
                .collect();
            let tables: Vec<usize> = c
                .tables
                .iter()
                .map(|t| {
                    assert!(t.links.is_empty() && t.funcs.is_empty(), "the tests of the linker and of the front end have these");
                    let at = image.len().next_multiple_of(8);
                    image.resize(at, 0);
                    image.extend_from_slice(&t.bytes);
                    at
                })
                .collect();
            let mut words = c.code.arm64().to_vec();
            for r in &c.relocs {
                let to = match r.target {
                    Target::Func(s) => by_sym[&s],
                    Target::Main => code_at[0],
                    // Some programs here have code of both tiers: they share one heap.
                    Target::Import(Import::C(CFn::Malloc)) if code < code_at[funcs.len()] => runtime_at(Runtime::Malloc),
                    Target::Import(Import::C(CFn::Realloc)) if code < code_at[funcs.len()] => runtime_at(Runtime::Realloc),
                    Target::Import(Import::C(CFn::Free)) if code < code_at[funcs.len()] => runtime_at(Runtime::Free),
                    Target::Import(i) => import_at[i.index()],
                    Target::Runtime(r) => runtime_at(r),
                    Target::Str(n) => strs[n as usize],
                    Target::Table(n) => tables[n as usize],
                    Target::FnLine => line,
                    Target::FnLineOf(s) => lines[&s],
                    // The code of panics names it, but only looks there for a place that a caller has.
                    Target::UnwindTable => line,
                    Target::Panicking => unreachable!("test loader uses abort mode"),
                    // It stands before the image.
                    Target::Heap => 0usize.wrapping_sub(HEAP_SIZE),
                    Target::Argv => 0usize.wrapping_sub(8),
                    Target::Win(_) => unreachable!("only for Windows"),
                } as i64;
                let from = code as i64 + r.at as i64 * 4;
                let w = &mut words[r.at as usize];
                match r.kind {
                    RelocKind::Branch26 => {
                        assert!(*w == 0x9400_0000 || *w == 0x1400_0000);
                        *w |= ((to - from) / 4) as u32 & 0x3FF_FFFF;
                    }
                    RelocKind::Page21 => {
                        assert_eq!(*w & !31, 0x9000_0000);
                        let pages = (to >> 12) - (from >> 12);
                        *w |= (pages as u32 & 3) << 29 | (pages as u32 >> 2 & 0x7FFFF) << 5;
                    }
                    RelocKind::PageOff12 => {
                        assert_eq!(*w & 0xFFFF_FC00, 0x9100_0000);
                        *w |= (to as u32 & 0xFFF) << 10;
                    }
                    RelocKind::Disp32 | RelocKind::RipRel32 => unreachable!("x86-64 reloc in ARM64 loader"),
                }
            }
            writes.push((code, words));
        }
        for (at, words) in writes {
            for (k, w) in words.iter().enumerate() {
                image[at + k * 4..][..4].copy_from_slice(&w.to_le_bytes());
            }
        }
        let len = image.len().next_multiple_of(Platform::host().page_size());
        let anon = if cfg!(target_os = "linux") { 0x22 } else { 0x1002 };
        unsafe {
            let base = mmap(std::ptr::null_mut(), HEAP_SIZE + len, 3, anon, -1, 0);
            assert!(base as isize != -1, "mmap failed");
            let base = base.byte_add(HEAP_SIZE);
            std::ptr::copy_nonoverlapping(image.as_ptr(), base.cast::<u8>(), image.len());
            assert_eq!(mprotect(base, len, 5), 0, "mprotect failed");
            icache_invalidate(base, len);
            Image { base: base.cast(), len: HEAP_SIZE + len, funcs: by_sym, start: runtime_at(Runtime::Start), _lock: lock }
        }
    }

    /// Calls a function that takes no F64 with hooks installed. Also returns
    /// what it printed, then `|`, then what it wrote to stderr.
    pub fn run(&self, sym: SymId, args: &[u64]) -> (Ran, Vec<u8>) {
        let (ran, out, _) = self.run_regs(sym, args, &[]);
        (ran, out)
    }

    /// `run` with arguments for d registers as well; the last result is d0.
    pub fn run_regs(&self, sym: SymId, args: &[u64], floats: &[u64]) -> (Ran, Vec<u8>, u64) {
        // Garbage in unused argument registers.
        let mut regs = [0xDEAD_BEEF_DEAD_BEEFu64; 16];
        regs[..args.len()].copy_from_slice(args);
        regs[8..8 + floats.len()].copy_from_slice(floats);
        unsafe {
            (*(&raw mut OUTPUT)).clear();
            (*(&raw mut ERRORS)).clear();
            let r = tovi_emit_test_enter(self.base.add(self.funcs[&sym]).cast(), regs.as_ptr());
            let [message, line, col, fn_line, len] = TOVI_EMIT_TEST_TRAP;
            let place = |message| Ran::Panic { message, line: line as u32 + *(fn_line as *const u32), col: col as u32 };
            let ran = match r.status {
                0 => Ran::Value(r.value),
                1 => place(match tovi_codegen::TRAP_MESSAGES.get(message as usize) {
                    Some(m) => m.to_string(),
                    None => CStr::from_ptr(message as *const c_char).to_str().unwrap().to_string(),
                }),
                3 => place(format!("index out of bounds: the len is {len} but the index is {message}")),
                4 => place(String::from_utf8_lossy(&*(&raw const MESSAGE)).into()),
                5 => Ran::Exit(r.value as i32),
                _ => Ran::Broken,
            };
            let out = &mut *(&raw mut OUTPUT);
            out.push(b'|');
            out.extend_from_slice(&*(&raw const ERRORS));
            (ran, std::mem::take(out), TOVI_EMIT_TEST_D0)
        }
    }

    /// Calls `Runtime::Start`.
    pub fn start(&self) -> i32 {
        unsafe {
            let f: extern "C" fn() -> i32 = std::mem::transmute(self.base.add(self.start));
            f()
        }
    }
}

/// An empty text may be anywhere, also at address 0.
unsafe fn bytes<'a>(at: *const u8, len: usize) -> &'a [u8] { if len == 0 { &[] } else { unsafe { std::slice::from_raw_parts(at, len) } } }
