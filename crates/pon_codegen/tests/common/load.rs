//! Lays compiled functions out in executable memory and calls them.
//!
//! With hooks, `printf`, `fwrite`, `write`, `exit` and the panic routines are
//! replaced by code that records what happened, and every call overwrites all
//! registers it may. `PrintF64` and `FormatF64` are the real ones in both cases.
use pon_ir::*;
use pon_ssa::interp::{mask, same, wide};
use std::collections::HashMap;
use std::ffi::{CStr, c_char, c_int, c_void};
use std::sync::{Mutex, MutexGuard};

/// Callee taking one u64 and returning 3x + 1.
pub const CLOBBER1: u32 = 1_000_001;
/// Callee taking eight u64 and returning a hash of them.
pub const CLOBBER8: u32 = 1_000_002;
/// Callee taking eight u64 and eight f64, returning an f64 that depends on
/// each and on their order.
pub const CLOBBER16: u32 = 1_000_003;

/// The same functions for the interpreter.
pub fn clobbers() -> Vec<IrFn> {
    use super::Builder;
    let ty = Ty::U64;
    let mut one = Builder::new(CLOBBER1, &[ty], ty);
    let (x, three, k) = (one.get(Local(0)), one.konst(ty, 3), one.konst(ty, 1));
    let v = one.bin(BinOp::Mul, ty, x, three, false);
    let v = one.bin(BinOp::Add, ty, v, k, false);
    one.ret(v);
    let hash = |b: &mut Builder| {
        let mut h = b.get(Local(0));
        for p in 1..8 {
            let (k, x) = (b.konst(ty, 31), b.get(Local(p)));
            h = b.bin(BinOp::Mul, ty, h, k, false);
            h = b.bin(BinOp::Add, ty, h, x, false);
        }
        h
    };
    let mut eight = Builder::new(CLOBBER8, &[ty; 8], ty);
    let h = hash(&mut eight);
    eight.ret(h);
    let mut types = [Ty::F64; 16];
    types[..8].fill(ty);
    let mut b = Builder::new(CLOBBER16, &types, Ty::F64);
    let mut v = b.get(Local(8));
    for p in 9..16 {
        let (k, x) = (b.push(Inst::Const { ty: Ty::F64, bits: 0.75f64.to_bits() }), b.get(Local(p)));
        v = b.bin(BinOp::Mul, Ty::F64, v, k, false);
        v = b.bin(BinOp::Add, Ty::F64, v, x, false);
    }
    let h = hash(&mut b);
    let h = b.push(Inst::Cast { from: ty, to: Ty::F64, a: h });
    let v = b.bin(BinOp::Add, Ty::F64, v, h, false);
    b.ret(v);
    vec![one.finish(), eight.finish(), b.finish()]
}

pub fn fn_line(sym: SymId) -> u32 { sym.0 * 1000 + 17 }

unsafe extern "C" {
    fn mmap(addr: *mut c_void, len: usize, prot: c_int, flags: c_int, fd: c_int, off: i64) -> *mut c_void;
    fn munmap(addr: *mut c_void, len: usize) -> c_int;
    fn mprotect(addr: *mut c_void, len: usize, prot: c_int) -> c_int;
    #[cfg(target_os = "macos")]
    fn sys_icache_invalidate(addr: *mut c_void, len: usize);
    #[cfg(target_os = "linux")]
    fn dlopen(name: *const c_char, flags: c_int) -> *mut c_void;
    fn dlsym(handle: *mut c_void, name: *const c_char) -> *mut c_void;

    fn pon_test_enter(f: *const c_void, args: *const u64) -> Outcome;
    fn pon_test_panic();
    fn pon_test_panic_bounds();
    fn pon_test_panic_bytes();
    fn pon_test_exit();
    fn pon_test_write_error();
    fn pon_test_printf();
    fn pon_test_fwrite();
    fn pon_test_clobber1();
    fn pon_test_clobber8();
    fn pon_test_clobber16();
}

unsafe fn icache_invalidate(addr: *mut c_void, len: usize) {
    #[cfg(target_os = "macos")]
    unsafe {
        sys_icache_invalidate(addr, len);
    }
    #[cfg(target_os = "linux")]
    unsafe {
        let mut ctr: usize;
        std::arch::asm!("mrs {}, ctr_el0", out(reg) ctr, options(nomem, nostack, preserves_flags));
        let dline = 4usize << ((ctr >> 16) & 0xF);
        let iline = 4usize << (ctr & 0xF);
        let start = addr as usize;
        let end = start + len;
        let mut p = start & !(dline - 1);
        while p < end {
            std::arch::asm!("dc cvau, {}", in(reg) p, options(nostack, preserves_flags));
            p += dline;
        }
        std::arch::asm!("dsb ish", options(nostack, preserves_flags));
        let mut p = start & !(iline - 1);
        while p < end {
            std::arch::asm!("ic ivau, {}", in(reg) p, options(nostack, preserves_flags));
            p += iline;
        }
        std::arch::asm!("dsb ish", "isb", options(nostack, preserves_flags));
    }
}

/// status 0: returned. 1, 3 and 4: panicked, see TRAP. 5: called exit. 2: broke a callee-saved register or sp.
#[repr(C)]
struct Outcome { value: u64, status: u64 }

/// C functions through code that then overwrites all registers it may.
#[cfg(target_os = "macos")]
macro_rules! wrap {
    ($($name:literal)*) => {
        std::arch::global_asm!(
            ".text", ".p2align 2",
            $(concat!(".globl _pon_test_c_", $name, "\n_pon_test_c_", $name, ":\n",
                "stp x29, x30, [sp, #-16]!\nbl _", $name, "\nbl _pon_test_clobber\nldp x29, x30, [sp], #16\nret\n"),)*
        );
    };
}
#[cfg(target_os = "linux")]
macro_rules! wrap {
    ($($name:literal)*) => {
        std::arch::global_asm!(
            ".text", ".p2align 2",
            $(concat!(".globl pon_test_c_", $name, "\npon_test_c_", $name, ":\n",
                "stp x29, x30, [sp, #-16]!\nbl ", $name, "\nbl pon_test_clobber\nldp x29, x30, [sp], #16\nret\n"),)*
        );
    };
}
#[cfg(target_os = "macos")]
wrap!("fmod" "pow" "sin" "cos" "tan" "atan2" "exp" "log" "log2" "log10"
    "malloc" "realloc" "free" "memcpy" "memmove" "memset" "memcmp" "calloc" "strtod" "strtof"
    "asin" "acos" "atan" "sinh" "cosh" "tanh" "exp2" "expm1" "log1p" "cbrt" "hypot" "fma"
    "powf" "sinf" "cosf" "tanf" "atan2f" "expf" "logf" "log2f" "log10f"
    "asinf" "acosf" "atanf" "sinhf" "coshf" "tanhf" "exp2f" "expm1f" "log1pf" "cbrtf" "hypotf"
    "mmap" "_NSGetArgv" "getenv" "fgetln" "ferror" "fflush" "__error" "signal" "strerror");
#[cfg(target_os = "linux")]
wrap!("fmod" "pow" "sin" "cos" "tan" "atan2" "exp" "log" "log2" "log10"
    "malloc" "realloc" "free" "memcpy" "memmove" "memset" "memcmp" "calloc" "strtod" "strtof"
    "asin" "acos" "atan" "sinh" "cosh" "tanh" "exp2" "expm1" "log1p" "cbrt" "hypot" "fma"
    "powf" "sinf" "cosf" "tanf" "atan2f" "expf" "logf" "log2f" "log10f"
    "asinf" "acosf" "atanf" "sinhf" "coshf" "tanhf" "exp2f" "expm1f" "log1pf" "cbrtf" "hypotf"
    "mmap" "getenv" "getline" "ferror" "fflush" "__errno_location" "signal" "strerror");

/// Address of a wrapper made by `wrap`.
fn wrapper(name: &str) -> usize {
    macro_rules! table {
        ($($name:ident $wrapped:ident)*) => {{
            unsafe extern "C" { $(fn $wrapped();)* }
            match name { $(stringify!($name) => $wrapped as *const () as usize,)* _ => panic!("no wrapper for {name}") }
        }};
    }
    #[cfg(target_os = "macos")]
    {
        table!(fmod pon_test_c_fmod pow pon_test_c_pow sin pon_test_c_sin cos pon_test_c_cos tan pon_test_c_tan
            atan2 pon_test_c_atan2 exp pon_test_c_exp log pon_test_c_log log2 pon_test_c_log2 log10 pon_test_c_log10
            malloc pon_test_c_malloc realloc pon_test_c_realloc free pon_test_c_free memcpy pon_test_c_memcpy
            memmove pon_test_c_memmove memset pon_test_c_memset memcmp pon_test_c_memcmp calloc pon_test_c_calloc strtod pon_test_c_strtod strtof pon_test_c_strtof
            asin pon_test_c_asin acos pon_test_c_acos atan pon_test_c_atan sinh pon_test_c_sinh cosh pon_test_c_cosh tanh pon_test_c_tanh
            exp2 pon_test_c_exp2 expm1 pon_test_c_expm1 log1p pon_test_c_log1p cbrt pon_test_c_cbrt hypot pon_test_c_hypot fma pon_test_c_fma
            powf pon_test_c_powf sinf pon_test_c_sinf cosf pon_test_c_cosf tanf pon_test_c_tanf atan2f pon_test_c_atan2f
            expf pon_test_c_expf logf pon_test_c_logf log2f pon_test_c_log2f log10f pon_test_c_log10f
            asinf pon_test_c_asinf acosf pon_test_c_acosf atanf pon_test_c_atanf sinhf pon_test_c_sinhf coshf pon_test_c_coshf tanhf pon_test_c_tanhf
            exp2f pon_test_c_exp2f expm1f pon_test_c_expm1f log1pf pon_test_c_log1pf cbrtf pon_test_c_cbrtf hypotf pon_test_c_hypotf
            mmap pon_test_c_mmap _NSGetArgv pon_test_c__NSGetArgv getenv pon_test_c_getenv fgetln pon_test_c_fgetln ferror pon_test_c_ferror fflush pon_test_c_fflush __error pon_test_c___error signal pon_test_c_signal strerror pon_test_c_strerror)
    }
    #[cfg(target_os = "linux")]
    {
        table!(fmod pon_test_c_fmod pow pon_test_c_pow sin pon_test_c_sin cos pon_test_c_cos tan pon_test_c_tan
            atan2 pon_test_c_atan2 exp pon_test_c_exp log pon_test_c_log log2 pon_test_c_log2 log10 pon_test_c_log10
            malloc pon_test_c_malloc realloc pon_test_c_realloc free pon_test_c_free memcpy pon_test_c_memcpy
            memmove pon_test_c_memmove memset pon_test_c_memset memcmp pon_test_c_memcmp calloc pon_test_c_calloc strtod pon_test_c_strtod strtof pon_test_c_strtof
            asin pon_test_c_asin acos pon_test_c_acos atan pon_test_c_atan sinh pon_test_c_sinh cosh pon_test_c_cosh tanh pon_test_c_tanh
            exp2 pon_test_c_exp2 expm1 pon_test_c_expm1 log1p pon_test_c_log1p cbrt pon_test_c_cbrt hypot pon_test_c_hypot fma pon_test_c_fma
            powf pon_test_c_powf sinf pon_test_c_sinf cosf pon_test_c_cosf tanf pon_test_c_tanf atan2f pon_test_c_atan2f
            expf pon_test_c_expf logf pon_test_c_logf log2f pon_test_c_log2f log10f pon_test_c_log10f
            asinf pon_test_c_asinf acosf pon_test_c_acosf atanf pon_test_c_atanf sinhf pon_test_c_sinhf coshf pon_test_c_coshf tanhf pon_test_c_tanhf
            exp2f pon_test_c_exp2f expm1f pon_test_c_expm1f log1pf pon_test_c_log1pf cbrtf pon_test_c_cbrtf hypotf pon_test_c_hypotf
            mmap pon_test_c_mmap getenv pon_test_c_getenv getline pon_test_c_getline ferror pon_test_c_ferror fflush pon_test_c_fflush __errno_location pon_test_c___errno_location signal pon_test_c_signal strerror pon_test_c_strerror)
    }
}

#[unsafe(no_mangle)]
static mut PON_TEST_SP: u64 = 0;
#[unsafe(no_mangle)]
static mut PON_TEST_TRAP: [u64; 6] = [0; 6];
/// d0 after a call.
#[unsafe(no_mangle)]
static mut PON_TEST_D0: u64 = 0;
static mut OUTPUT: Vec<u8> = Vec::new();
static mut ERRORS: Vec<u8> = Vec::new();
/// The hooks use global state, so only one test may run code at a time.
static LOCK: Mutex<()> = Mutex::new(());

#[cfg(target_os = "macos")]
std::arch::global_asm!(
    r#"
.text
.p2align 2
.globl _pon_test_enter
_pon_test_enter:
    stp x29, x30, [sp, #-160]!
    mov x29, sp
    stp x19, x20, [sp, #16]
    stp x21, x22, [sp, #32]
    stp x23, x24, [sp, #48]
    stp x25, x26, [sp, #64]
    stp x27, x28, [sp, #80]
    stp d8, d9, [sp, #96]
    stp d10, d11, [sp, #112]
    stp d12, d13, [sp, #128]
    stp d14, d15, [sp, #144]
    adrp x9, _PON_TEST_SP@PAGE
    mov x10, sp
    str x10, [x9, _PON_TEST_SP@PAGEOFF]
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
    fmov d8, x19
    fmov d9, x20
    fmov d10, x21
    fmov d11, x22
    fmov d12, x23
    fmov d13, x24
    fmov d14, x25
    fmov d15, x26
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
    fmov d16, x9
    fmov d23, x10
    fmov d24, x11
    fmov d29, x12
    fmov d30, x13
    fmov d31, x14
    blr x16
    adrp x9, _PON_TEST_D0@PAGE
    str d0, [x9, _PON_TEST_D0@PAGEOFF]
    mov x1, #2
    mov x9, sp
    cmp x9, x29
    b.ne 2f
    adrp x9, _PON_TEST_SP@PAGE
    ldr x9, [x9, _PON_TEST_SP@PAGEOFF]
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
    fmov x9, d8
    cmp x9, x19
    b.ne 2f
    fmov x9, d9
    cmp x9, x20
    b.ne 2f
    fmov x9, d10
    cmp x9, x21
    b.ne 2f
    fmov x9, d11
    cmp x9, x22
    b.ne 2f
    fmov x9, d12
    cmp x9, x23
    b.ne 2f
    fmov x9, d13
    cmp x9, x24
    b.ne 2f
    fmov x9, d14
    cmp x9, x25
    b.ne 2f
    fmov x9, d15
    cmp x9, x26
    b.ne 2f
    mov x1, #0
2:  adrp x9, _PON_TEST_SP@PAGE
    ldr x9, [x9, _PON_TEST_SP@PAGEOFF]
    mov sp, x9
    ldp x19, x20, [sp, #16]
    ldp x21, x22, [sp, #32]
    ldp x23, x24, [sp, #48]
    ldp x25, x26, [sp, #64]
    ldp x27, x28, [sp, #80]
    ldp d8, d9, [sp, #96]
    ldp d10, d11, [sp, #112]
    ldp d12, d13, [sp, #128]
    ldp d14, d15, [sp, #144]
    ldp x29, x30, [sp], #160
    ret

.globl _pon_test_panic
_pon_test_panic:
    ldr x9, [sp]            // faults if sp is misaligned
    adrp x9, _PON_TEST_TRAP@PAGE
    add x9, x9, _PON_TEST_TRAP@PAGEOFF
    stp x0, x1, [x9]
    stp x2, x3, [x9, #16]
    mov x1, #1
    b 2b

.globl _pon_test_panic_bounds
_pon_test_panic_bounds:
    ldr x9, [sp]
    adrp x9, _PON_TEST_TRAP@PAGE
    add x9, x9, _PON_TEST_TRAP@PAGEOFF
    stp x0, x1, [x9]
    stp x2, x3, [x9, #16]
    str x4, [x9, #32]
    mov x1, #3
    b 2b

.globl _pon_test_panic_bytes
_pon_test_panic_bytes:
    ldr x9, [sp]
    adrp x9, _PON_TEST_TRAP@PAGE
    add x9, x9, _PON_TEST_TRAP@PAGEOFF
    stp x0, x1, [x9]
    stp x2, x3, [x9, #16]
    stp x4, x5, [x9, #32]
    // The message may lie in the frame, which is about to go.
    mov x0, x4
    mov x1, x5
    bl _pon_test_message
    mov x1, #4
    b 2b

.globl _pon_test_exit
_pon_test_exit:
    ldr x9, [sp]
    mov x1, #5
    b 2b

.macro CLOBBER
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
    fmov d1, x1
    fmov d2, x2
    fmov d3, x3
    fmov d4, x4
    fmov d5, x5
    fmov d6, x6
    fmov d7, x7
    fmov d16, x1
    fmov d17, x2
    fmov d18, x3
    fmov d19, x4
    fmov d20, x5
    fmov d21, x6
    fmov d22, x7
    fmov d23, x8
    fmov d24, x9
    fmov d25, x10
    fmov d26, x11
    fmov d27, x12
    fmov d28, x13
    fmov d29, x14
    fmov d30, x15
    fmov d31, x1
    cmp x1, x2
.endm

_pon_test_clobber:
    CLOBBER
    ret

.globl _pon_test_printf
_pon_test_printf:
    stp x29, x30, [sp, #-16]!
    mov x29, sp
    add x1, sp, #16
    ldr x2, [sp]
    bl _pon_test_format
    mov x0, #0
    fmov d0, x0
    CLOBBER
    ldp x29, x30, [sp], #16
    ret

.globl _pon_test_fwrite
_pon_test_fwrite:
    stp x29, x30, [sp, #-16]!
    mov x29, sp
    bl _pon_test_write
    fmov d0, x0
    CLOBBER
    ldp x29, x30, [sp], #16
    ret

.globl _pon_test_write_error
_pon_test_write_error:
    stp x29, x30, [sp, #-16]!
    mov x29, sp
    bl _pon_test_error
    fmov d0, x0
    CLOBBER
    ldp x29, x30, [sp], #16
    ret

.globl _pon_test_clobber1
_pon_test_clobber1:
    ldr x9, [sp]
    add x0, x0, x0, lsl #1
    add x0, x0, #1
    CLOBBER
    ret

.globl _pon_test_clobber8
_pon_test_clobber8:
    ldr x9, [sp]
    mov x9, #31
    madd x0, x0, x9, x1
    madd x0, x0, x9, x2
    madd x0, x0, x9, x3
    madd x0, x0, x9, x4
    madd x0, x0, x9, x5
    madd x0, x0, x9, x6
    madd x0, x0, x9, x7
    fmov d0, x9
    CLOBBER
    ret

.globl _pon_test_clobber16
_pon_test_clobber16:
    ldr x9, [sp]
    mov x9, #31
    madd x0, x0, x9, x1
    madd x0, x0, x9, x2
    madd x0, x0, x9, x3
    madd x0, x0, x9, x4
    madd x0, x0, x9, x5
    madd x0, x0, x9, x6
    madd x0, x0, x9, x7
    ucvtf d17, x0
    fmov d16, #0.75
    fmul d0, d0, d16
    fadd d0, d0, d1
    fmul d0, d0, d16
    fadd d0, d0, d2
    fmul d0, d0, d16
    fadd d0, d0, d3
    fmul d0, d0, d16
    fadd d0, d0, d4
    fmul d0, d0, d16
    fadd d0, d0, d5
    fmul d0, d0, d16
    fadd d0, d0, d6
    fmul d0, d0, d16
    fadd d0, d0, d7
    fadd d0, d0, d17
    movn x0, #10
    CLOBBER
    ret
"#
);

#[cfg(target_os = "linux")]
std::arch::global_asm!(
    r#"
.text
.p2align 2
.globl pon_test_enter
pon_test_enter:
    stp x29, x30, [sp, #-160]!
    mov x29, sp
    stp x19, x20, [sp, #16]
    stp x21, x22, [sp, #32]
    stp x23, x24, [sp, #48]
    stp x25, x26, [sp, #64]
    stp x27, x28, [sp, #80]
    stp d8, d9, [sp, #96]
    stp d10, d11, [sp, #112]
    stp d12, d13, [sp, #128]
    stp d14, d15, [sp, #144]
    adrp x9, :pg_hi21:PON_TEST_SP
    mov x10, sp
    str x10, [x9, :lo12:PON_TEST_SP]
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
    fmov d8, x19
    fmov d9, x20
    fmov d10, x21
    fmov d11, x22
    fmov d12, x23
    fmov d13, x24
    fmov d14, x25
    fmov d15, x26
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
    fmov d16, x9
    fmov d23, x10
    fmov d24, x11
    fmov d29, x12
    fmov d30, x13
    fmov d31, x14
    blr x16
    adrp x9, :pg_hi21:PON_TEST_D0
    str d0, [x9, :lo12:PON_TEST_D0]
    mov x1, #2
    mov x9, sp
    cmp x9, x29
    b.ne 2f
    adrp x9, :pg_hi21:PON_TEST_SP
    ldr x9, [x9, :lo12:PON_TEST_SP]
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
    fmov x9, d8
    cmp x9, x19
    b.ne 2f
    fmov x9, d9
    cmp x9, x20
    b.ne 2f
    fmov x9, d10
    cmp x9, x21
    b.ne 2f
    fmov x9, d11
    cmp x9, x22
    b.ne 2f
    fmov x9, d12
    cmp x9, x23
    b.ne 2f
    fmov x9, d13
    cmp x9, x24
    b.ne 2f
    fmov x9, d14
    cmp x9, x25
    b.ne 2f
    fmov x9, d15
    cmp x9, x26
    b.ne 2f
    mov x1, #0
2:  adrp x9, :pg_hi21:PON_TEST_SP
    ldr x9, [x9, :lo12:PON_TEST_SP]
    mov sp, x9
    ldp x19, x20, [sp, #16]
    ldp x21, x22, [sp, #32]
    ldp x23, x24, [sp, #48]
    ldp x25, x26, [sp, #64]
    ldp x27, x28, [sp, #80]
    ldp d8, d9, [sp, #96]
    ldp d10, d11, [sp, #112]
    ldp d12, d13, [sp, #128]
    ldp d14, d15, [sp, #144]
    ldp x29, x30, [sp], #160
    ret

.globl pon_test_panic
pon_test_panic:
    ldr x9, [sp]
    adrp x9, :pg_hi21:PON_TEST_TRAP
    add x9, x9, :lo12:PON_TEST_TRAP
    stp x0, x1, [x9]
    stp x2, x3, [x9, #16]
    mov x1, #1
    b 2b

.globl pon_test_panic_bounds
pon_test_panic_bounds:
    ldr x9, [sp]
    adrp x9, :pg_hi21:PON_TEST_TRAP
    add x9, x9, :lo12:PON_TEST_TRAP
    stp x0, x1, [x9]
    stp x2, x3, [x9, #16]
    str x4, [x9, #32]
    mov x1, #3
    b 2b

.globl pon_test_panic_bytes
pon_test_panic_bytes:
    ldr x9, [sp]
    adrp x9, :pg_hi21:PON_TEST_TRAP
    add x9, x9, :lo12:PON_TEST_TRAP
    stp x0, x1, [x9]
    stp x2, x3, [x9, #16]
    stp x4, x5, [x9, #32]
    mov x0, x4
    mov x1, x5
    bl pon_test_message
    mov x1, #4
    b 2b

.globl pon_test_exit
pon_test_exit:
    ldr x9, [sp]
    mov x1, #5
    b 2b

.macro CLOBBER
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
    fmov d1, x1
    fmov d2, x2
    fmov d3, x3
    fmov d4, x4
    fmov d5, x5
    fmov d6, x6
    fmov d7, x7
    fmov d16, x1
    fmov d17, x2
    fmov d18, x3
    fmov d19, x4
    fmov d20, x5
    fmov d21, x6
    fmov d22, x7
    fmov d23, x8
    fmov d24, x9
    fmov d25, x10
    fmov d26, x11
    fmov d27, x12
    fmov d28, x13
    fmov d29, x14
    fmov d30, x15
    fmov d31, x1
    cmp x1, x2
.endm

pon_test_clobber:
    CLOBBER
    ret

.globl pon_test_printf
pon_test_printf:
    stp x29, x30, [sp, #-144]!
    mov x29, sp
    stp x1, x2, [sp, #16]
    stp x3, x4, [sp, #32]
    stp x5, x6, [sp, #48]
    str x7, [sp, #64]
    stp d0, d1, [sp, #80]
    stp d2, d3, [sp, #96]
    stp d4, d5, [sp, #112]
    stp d6, d7, [sp, #128]
    add x1, sp, #16
    add x2, sp, #80
    add x3, sp, #144
    ldr x4, [sp]
    bl pon_test_format_linux
    mov x0, #0
    fmov d0, x0
    CLOBBER
    ldp x29, x30, [sp], #144
    ret

.globl pon_test_fwrite
pon_test_fwrite:
    stp x29, x30, [sp, #-16]!
    mov x29, sp
    bl pon_test_write
    fmov d0, x0
    CLOBBER
    ldp x29, x30, [sp], #16
    ret

.globl pon_test_write_error
pon_test_write_error:
    stp x29, x30, [sp, #-16]!
    mov x29, sp
    bl pon_test_error
    fmov d0, x0
    CLOBBER
    ldp x29, x30, [sp], #16
    ret

.globl pon_test_clobber1
pon_test_clobber1:
    ldr x9, [sp]
    add x0, x0, x0, lsl #1
    add x0, x0, #1
    CLOBBER
    ret

.globl pon_test_clobber8
pon_test_clobber8:
    ldr x9, [sp]
    mov x9, #31
    madd x0, x0, x9, x1
    madd x0, x0, x9, x2
    madd x0, x0, x9, x3
    madd x0, x0, x9, x4
    madd x0, x0, x9, x5
    madd x0, x0, x9, x6
    madd x0, x0, x9, x7
    fmov d0, x9
    CLOBBER
    ret

.globl pon_test_clobber16
pon_test_clobber16:
    ldr x9, [sp]
    mov x9, #31
    madd x0, x0, x9, x1
    madd x0, x0, x9, x2
    madd x0, x0, x9, x3
    madd x0, x0, x9, x4
    madd x0, x0, x9, x5
    madd x0, x0, x9, x6
    madd x0, x0, x9, x7
    ucvtf d17, x0
    fmov d16, #0.75
    fmul d0, d0, d16
    fadd d0, d0, d1
    fmul d0, d0, d16
    fadd d0, d0, d2
    fmul d0, d0, d16
    fadd d0, d0, d3
    fmul d0, d0, d16
    fadd d0, d0, d4
    fmul d0, d0, d16
    fadd d0, d0, d5
    fmul d0, d0, d16
    fadd d0, d0, d6
    fmul d0, d0, d16
    fadd d0, d0, d7
    fadd d0, d0, d17
    movn x0, #10
    CLOBBER
    ret
"#
);

/// Stands in for printf: supports what the code generator uses.
#[unsafe(no_mangle)]
unsafe extern "C" fn pon_test_format(fmt: *const c_char, mut args: *const u64, mut frame: *const u64) {
    // The chain of frame records must lead back to `pon_test_enter`.
    while frame as u64 != unsafe { PON_TEST_SP } {
        let next = unsafe { *frame } as *const u64;
        assert!(next > frame && next as u64 <= unsafe { PON_TEST_SP }, "broken frame record");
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
        let (len, text) = if fmt[0] == b'.' {
            let end = fmt.iter().position(|&c| c == b'f').unwrap();
            let digits = std::str::from_utf8(&fmt[1..end]).unwrap().parse::<usize>().unwrap();
            // As C writes it.
            (end + 1, format!("{:.digits$}", f64::from_bits(v)).replace("NaN", "nan"))
        } else if fmt.starts_with(b"lld") {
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

#[cfg(target_os = "linux")]
#[unsafe(no_mangle)]
unsafe extern "C" fn pon_test_format_linux(
    fmt: *const c_char,
    ints: *const u64,
    floats: *const u64,
    mut stack: *const u64,
    mut frame: *const u64,
) {
    while frame as u64 != unsafe { PON_TEST_SP } {
        let next = unsafe { *frame } as *const u64;
        assert!(next > frame && next as u64 <= unsafe { PON_TEST_SP }, "broken frame record");
        frame = next;
    }
    let out = unsafe { &mut *(&raw mut OUTPUT) };
    let mut fmt = unsafe { CStr::from_ptr(fmt) }.to_bytes();
    let (mut gi, mut fi) = (0usize, 0usize);
    while let Some(at) = fmt.iter().position(|&c| c == b'%') {
        out.extend_from_slice(&fmt[..at]);
        fmt = &fmt[at + 1..];
        if fmt[0] == b'%' {
            out.push(b'%');
            fmt = &fmt[1..];
            continue;
        }
        let (len, text) = if fmt[0] == b'.' {
            let v = if fi < 8 {
                let x = unsafe { *floats.add(fi) };
                fi += 1;
                x
            } else {
                let x = unsafe { *stack };
                stack = unsafe { stack.add(1) };
                x
            };
            let end = fmt.iter().position(|&c| c == b'f').unwrap();
            let digits = std::str::from_utf8(&fmt[1..end]).unwrap().parse::<usize>().unwrap();
            (end + 1, format!("{:.digits$}", f64::from_bits(v)).replace("NaN", "nan"))
        } else {
            let v = if gi < 7 {
                let x = unsafe { *ints.add(gi) };
                gi += 1;
                x
            } else {
                let x = unsafe { *stack };
                stack = unsafe { stack.add(1) };
                x
            };
            if fmt.starts_with(b"lld") {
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
            }
        };
        out.extend_from_slice(text.as_bytes());
        fmt = &fmt[len..];
    }
    out.extend_from_slice(fmt);
}

#[unsafe(no_mangle)]
unsafe extern "C" fn pon_test_write(at: *const u8, size: usize, count: usize, file: *mut c_void) -> usize {
    unsafe {
        assert_eq!((size, file), (1, test_stdout()));
        (*(&raw mut OUTPUT)).extend_from_slice(bytes(at, count));
    }
    count
}

static mut MESSAGE: Vec<u8> = Vec::new();
#[unsafe(no_mangle)]
unsafe extern "C" fn pon_test_message(at: *const u8, len: usize) {
    unsafe { *(&raw mut MESSAGE) = bytes(at, len).to_vec() };
}

#[unsafe(no_mangle)]
unsafe extern "C" fn pon_test_error(file: c_int, at: *const u8, len: usize) -> usize {
    assert_eq!(file, 2);
    unsafe { (*(&raw mut ERRORS)).extend_from_slice(bytes(at, len)) };
    len
}

#[derive(Debug, PartialEq, Eq)]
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
    print_f64: usize,
    print_f32: usize,
    format: usize,
    format_int: usize,
    _lock: MutexGuard<'static, ()>,
}

unsafe extern "C" {
    #[cfg(target_os = "macos")]
    static __stdoutp: *mut c_void;
    #[cfg(target_os = "linux")]
    static stdout: *mut c_void;
}

unsafe fn test_stdout() -> *mut c_void {
    #[cfg(target_os = "macos")]
    unsafe { __stdoutp }
    #[cfg(target_os = "linux")]
    unsafe { stdout }
}

fn test_stdout_ptr() -> usize {
    #[cfg(target_os = "macos")]
    { &raw const __stdoutp as usize }
    #[cfg(target_os = "linux")]
    { &raw const stdout as usize }
}

/// Address of a C function.
fn symbol(name: &str) -> usize {
    #[cfg(target_os = "linux")]
    {
        static LIBM: std::sync::Once = std::sync::Once::new();
        LIBM.call_once(|| unsafe {
            let libm = dlopen(c"libm.so.6".as_ptr(), 0x101);
            assert!(!libm.is_null(), "dlopen(libm.so.6) failed");
        });
    }
    let name = std::ffi::CString::new(name).unwrap();
    #[cfg(target_os = "macos")]
    let handle = -2isize as *mut c_void;
    #[cfg(target_os = "linux")]
    let handle = std::ptr::null_mut();
    let at = unsafe { dlsym(handle, name.as_ptr()) } as usize;
    assert_ne!(at, 0, "no {name:?}");
    at
}

impl Drop for Image {
    fn drop(&mut self) { unsafe { munmap(self.base.sub(HEAP_SIZE).cast(), self.len) }; }
}

impl Image {
    /// The first function is `main`. `real` uses libSystem and the real panic
    /// routine instead of the hooks.
    pub fn new(funcs: &[(SymId, CompiledFn)], real: bool) -> Image {
        let lock = LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let runtime = pon_codegen::runtime();
        let all: Vec<(&CompiledFn, SymId)> =
            funcs.iter().map(|(s, c)| (c, *s)).chain(runtime.iter().map(|(_, c)| (c, SymId(0)))).collect();
        let runtime_at = |r: Runtime| funcs.len() + runtime.iter().position(|x| x.0 == r).unwrap();

        // Code, then veneers, then data.
        let mut code_at = vec![];
        let mut at = 0;
        for (c, _) in &all {
            code_at.push(at);
            at += c.code.byte_len();
        }
        let mut image = vec![0u8; at.next_multiple_of(16)];
        let mut veneer = |words: [u32; 2], to: usize| {
            let at = image.len();
            image.extend(words[0].to_le_bytes());
            image.extend(words[1].to_le_bytes());
            image.extend((to as u64).to_le_bytes());
            at
        };
        const JUMP: [u32; 2] = [0x5800_0050, 0xD61F_0200]; // ldr x16, .+8; br x16
        const VALUE: [u32; 2] = [0x5800_0040, 0xD65F_03C0]; // ldr x0, .+8; ret
        let imports = Import::ALL.map(|i| {
            let sym = i.symbol_for(Platform::host());
            if sym.is_empty() { return 0; }
            let name = if Platform::host().os() == Os::MacOs { &sym[1..] } else { sym };
            match i {
                Import::C(CFn::Stdout) => veneer(VALUE, test_stdout_ptr()),
                Import::C(CFn::Stdin) => veneer(VALUE, symbol(name)),
                Import::Printf if !real => veneer(JUMP, pon_test_printf as *const () as usize),
                Import::C(CFn::Fwrite) if !real => veneer(JUMP, pon_test_fwrite as *const () as usize),
                Import::C(CFn::Exit) if !real => veneer(JUMP, pon_test_exit as *const () as usize),
                Import::C(CFn::Write) if !real => veneer(JUMP, pon_test_write_error as *const () as usize),
                Import::Fmod | Import::C(_) if !real => veneer(JUMP, wrapper(name)),
                _ => veneer(JUMP, symbol(name)),
            }
        });
        let mut hook = |r: Runtime, to: unsafe extern "C" fn()| if real { code_at[runtime_at(r)] } else { veneer(JUMP, to as *const () as usize) };
        let panic_at = hook(Runtime::Panic, pon_test_panic);
        let bounds_at = hook(Runtime::PanicBounds, pon_test_panic_bounds);
        let bytes_at = hook(Runtime::PanicBytes, pon_test_panic_bytes);
        let clobbers = [(CLOBBER1, pon_test_clobber1 as *const ()), (CLOBBER8, pon_test_clobber8 as *const ()), (CLOBBER16, pon_test_clobber16 as *const ())]
            .map(|(sym, to)| (SymId(sym), veneer(JUMP, to as usize)));
        let file_name = image.len();
        image.extend(b"dir/test file.pon\0");

        let mut by_sym: HashMap<SymId, usize> = funcs.iter().zip(&code_at).map(|((s, _), &a)| (*s, a)).collect();
        by_sym.extend(clobbers);

        let mut writes = vec![];
        for ((c, sym), &code) in all.iter().zip(&code_at) {
            let line = image.len().next_multiple_of(4);
            image.resize(line, 0);
            image.extend(fn_line(*sym).to_le_bytes());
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
                    Target::Import(i) => imports[i.index()],
                    Target::Runtime(Runtime::Panic) => panic_at,
                    Target::Runtime(Runtime::PanicBounds) => bounds_at,
                    Target::Runtime(Runtime::PanicBytes) => bytes_at,
                    Target::Runtime(r) => code_at[runtime_at(r)],
                    Target::Str(n) => strs[n as usize],
                    Target::Table(n) => tables[n as usize],
                    Target::FnLine => line,
                    Target::FnLineOf(_) => unreachable!("only the optimizer uses this"),
                    Target::FileName => file_name,
                    // It stands before the image.
                    Target::Heap => 0usize.wrapping_sub(HEAP_SIZE),
                    Target::Argv => 0,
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
        let len = image.len().next_multiple_of(Platform::host().page_size() as usize);
        #[cfg(target_os = "macos")]
        const MAP_FLAGS: c_int = 0x1002;
        #[cfg(target_os = "linux")]
        const MAP_FLAGS: c_int = 0x22;
        unsafe {
            let base = mmap(std::ptr::null_mut(), HEAP_SIZE + len, 3, MAP_FLAGS, -1, 0);
            assert!(base as isize != -1, "mmap failed");
            let base = base.byte_add(HEAP_SIZE);
            std::ptr::copy_nonoverlapping(image.as_ptr(), base.cast::<u8>(), image.len());
            assert_eq!(mprotect(base, len, 5), 0, "mprotect failed");
            icache_invalidate(base, len);
            Image {
                base: base.cast(),
                len: HEAP_SIZE + len,
                funcs: by_sym,
                start: code_at[runtime_at(Runtime::Start)],
                print_f64: code_at[runtime_at(Runtime::PrintF64)],
                print_f32: code_at[runtime_at(Runtime::PrintF32)],
                format: code_at[runtime_at(Runtime::FormatF64)],
                format_int: code_at[runtime_at(Runtime::FormatInt)],
                _lock: lock,
            }
        }
    }

    /// Calls a function with hooks installed. Arguments and result have zeros
    /// above the width of their type, and there is one NaN. Also returns what
    /// the function printed, then `|`, then what it wrote to stderr.
    pub fn run(&self, f: &IrFn, args: &[u64]) -> (Ran, Vec<u8>) {
        // Garbage in unused argument registers, and above an i8, i16 or i32.
        let mut regs = [0xDEAD_BEEF_DEAD_BEEFu64; 16];
        let mut next = [0, 8];
        for (&ty, &a) in f.locals.iter().zip(args) {
            let next = &mut next[ty.is_float() as usize];
            regs[*next] = match ty {
                Ty::I8 => 0xBAD0_BAD0 << 32 | a as i8 as u32 as u64,
                Ty::I16 => 0xBAD0_BAD0 << 32 | a as i16 as u32 as u64,
                Ty::I32 => 0xBAD0_BAD0 << 32 | a,
                Ty::F32 => 0xBAD0_BAD0 << 32 | a,
                _ => a,
            };
            *next += 1;
        }
        unsafe {
            (*(&raw mut OUTPUT)).clear();
            (*(&raw mut ERRORS)).clear();
            let r = pon_test_enter(self.base.add(self.funcs[&f.sym]).cast(), regs.as_ptr());
            let ran = match r.status {
                0 => Ran::Value(match f.ret {
                    Ty::Unit => 0,
                    Ty::F64 => same(Ty::F64, PON_TEST_D0),
                    Ty::F32 => same(Ty::F32, PON_TEST_D0 & 0xFFFF_FFFF),
                    // The convention says what the rest of the register holds.
                    Ty::I8 | Ty::I16 if r.value as u32 != wide(f.ret, r.value) as u32 => return (Ran::Broken, vec![]),
                    Ty::I8 | Ty::I16 | Ty::I32 => mask(f.ret, r.value),
                    _ => r.value,
                }),
                3 => {
                    let [index, line, col, fn_line, len, _] = PON_TEST_TRAP;
                    let message = format!("index out of bounds: the len is {len} but the index is {index}");
                    Ran::Panic { message, line: line as u32 + *(fn_line as *const u32), col: col as u32 }
                }
                4 => {
                    let [_, line, col, fn_line, ..] = PON_TEST_TRAP;
                    let message = String::from_utf8_lossy(&*(&raw const MESSAGE)).into();
                    Ran::Panic { message, line: line as u32 + *(fn_line as *const u32), col: col as u32 }
                }
                5 => Ran::Exit(r.value as i32),
                1 => {
                    let [message, line, col, fn_line, ..] = PON_TEST_TRAP;
                    let message = match pon_codegen::TRAP_MESSAGES.get(message as usize) {
                        Some(m) => m.to_string(),
                        None => CStr::from_ptr(message as *const c_char).to_str().unwrap().to_string(),
                    };
                    Ran::Panic { message, line: line as u32 + *(fn_line as *const u32), col: col as u32 }
                }
                _ => Ran::Broken,
            };
            let out = &mut *(&raw mut OUTPUT);
            out.push(b'|');
            out.extend_from_slice(&*(&raw const ERRORS));
            (ran, std::mem::take(out))
        }
    }

    /// What `Runtime::PrintF64` prints.
    pub fn print_f64(&self, x: f64) -> &[u8] {
        unsafe {
            let out = &mut *(&raw mut OUTPUT);
            out.clear();
            let regs = [x.to_bits(); 16];
            assert_eq!(pon_test_enter(self.base.add(self.print_f64).cast(), regs.as_ptr()).status, 0);
            out
        }
    }

    /// What `Runtime::PrintF32` prints.
    pub fn print_f32(&self, x: f32) -> &[u8] {
        unsafe {
            let out = &mut *(&raw mut OUTPUT);
            out.clear();
            let regs = [x.to_bits() as u64 | 0xBAD0_BAD0 << 32; 16];
            assert_eq!(pon_test_enter(self.base.add(self.print_f32).cast(), regs.as_ptr()).status, 0);
            out
        }
    }

    /// Calls `Runtime::FormatF64` with a buffer of just the promised size, at the
    /// given distance from where it is aligned.
    pub fn format<'a>(&self, mode: u32, bits: u64, room: &'a mut Vec<u8>) -> &'a str {
        const GUARD: usize = 64;
        let size = FORMAT_ROOM as usize + mode.saturating_sub(pon_codegen::FORMAT_FIXED) as usize;
        room.clear();
        room.resize(size + 2 * GUARD, 0xEE);
        let mut regs = [bits; 16];
        regs[0] = unsafe { room.as_ptr().add(GUARD) } as u64;
        regs[2] = 0xBAD << 32 | mode as u64;
        let entry = if mode >= pon_codegen::FORMAT_UNSIGNED && mode <= pon_codegen::FORMAT_BOOL { self.format_int } else { self.format };
        let r = unsafe { pon_test_enter(self.base.add(entry).cast(), regs.as_ptr()) };
        assert_eq!(r.status, 0);
        assert!(room[..GUARD].iter().chain(&room[GUARD + size..]).all(|&b| b == 0xEE), "wrote outside the buffer");
        std::str::from_utf8(&room[GUARD..GUARD + r.value as usize]).unwrap()
    }

    /// Calls `Runtime::FormatF64` into a caller-supplied buffer without per-call memset.
    pub fn format_fast<'a>(&self, mode: u32, bits: u64, buf: &'a mut [u8; FORMAT_ROOM as usize]) -> &'a str {
        let mut regs = [bits; 16];
        regs[0] = buf.as_mut_ptr() as u64;
        regs[2] = mode as u64;
        let entry = if mode >= pon_codegen::FORMAT_UNSIGNED && mode <= pon_codegen::FORMAT_BOOL { self.format_int } else { self.format };
        let r = unsafe { pon_test_enter(self.base.add(entry).cast(), regs.as_ptr()) };
        assert_eq!(r.status, 0);
        std::str::from_utf8(&buf[..r.value as usize]).unwrap()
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
