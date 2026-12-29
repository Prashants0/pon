//! IR to ARM64 (Apple ABI) machine code in one pass. See docs/DESIGN.md.
//!
//! `gen` does the work: one analysis pass over the IR (use counts, live
//! intervals of locals), a linear scan that gives locals registers or stack
//! slots, then one emission pass. `enc` holds instruction encodings and
//! `runtime` the routines every program gets.
//!
//! # Conventions between Pon functions
//!
//! These add to the Apple ARM64 C ABI. Another backend must keep to them if its
//! functions are linked with this crate's.
//! * Arguments that are not F64 go to x0-x7 and F64 arguments to d0-d7, each kind
//!   counted on its own, in order. None go to the stack. The result is in x0 or d0.
//! * `u8`, `u16` and `u32` are zero-extended to 64 bits. `i8` and `i16` are
//!   sign-extended to 32 bits, and the upper half of an `i8`, `i16` or `i32` is
//!   unspecified. `bool` is exactly 0 or 1 in all 64 bits. This holds for
//!   arguments and results.
//! * x19-x28 and all of d8-d15 belong to the caller. x18 is never touched.
//!
//! C functions get their arguments the same way: that satisfies the C ABI,
//! which wants 32 good bits of an `int`, and only the low 32 bits of an `int`
//! result mean anything.
//!
//! # `Runtime::Panic`
//!
//! Reached by `bl` (or `b`) with sp 16-byte aligned. It never returns, so it
//! needs no frame record and the caller need not restore anything.
//!
//! | Register | Holds |
//! |---|---|
//! | x0 | Below 16: a `T_*` trap number, an index into [`TRAP_MESSAGES`]. Otherwise the address of a NUL-terminated message, which may contain `%`. All 64 bits count. |
//! | w1 | `Pos::line`, relative to the `fn` line |
//! | w2 | `Pos::col` |
//! | x3 | Address of the u32 line of the `fn` keyword: `Target::FnLine`, or `Target::FnLineOf` for inlined code |
//!
//! It prints line `*x3 + w1` and clobbers everything. Messages come from
//! `CompiledFn::strs` through `Target::Str`. This crate gives each trap a cold
//! stub that sets x0-x2 and branches to a tail shared by the whole function,
//! which sets x3 and does the `bl`.
//!
//! # `Runtime::PanicBounds`
//!
//! Reached like `Runtime::Panic`, for `Inst::Bounds`: x0 holds the index, x4 the
//! length, and w1, w2 and x3 the position exactly as above.
//!
//! # `Runtime::PrintF64`
//!
//! An ordinary C-ABI function: `bl` it with the value in d0. No result.
//!
//! # `Runtime::PanicBytes`
//!
//! Reached like `Runtime::Panic`, for `Inst::PanicBytes`: x4 holds the address
//! and x5 the length of the message, and w1, w2 and x3 the position as above.
//!
//! # `Runtime::FormatF64`
//!
//! An ordinary C-ABI function that does `Inst::Format` for `f64` and `f32`, and
//! `Inst::FormatFixed`. x0 is the address of the buffer and w2 says what to
//! write: one of `FORMAT_F64`, `FORMAT_DEBUG`, `FORMAT_F32`, `FORMAT_F32_DEBUG`,
//! or `FORMAT_FIXED + digits` (see [`format_mode`]). The value is in d0 (`f64`
//! or `FormatFixed`) or s0 (`f32`). The result is the length. It uses only the
//! room the instruction promises, but may leave anything behind the text.
//!
//! # `Runtime::FormatInt`
//!
//! An ordinary C-ABI function that does `Inst::Format` for integers and `bool`,
//! kept separate from `FormatF64` so integer-only binaries omit float tables.
//! x0 is the buffer, x1 is the value (extended like any argument), and w2 is
//! one of `FORMAT_UNSIGNED`, `FORMAT_I32`, `FORMAT_I64`, or `FORMAT_BOOL`.
//! Returns the length written.
//!
//! # `Runtime::Malloc`, `Realloc`, `Free`
//!
//! As the C functions, but they overwrite less: see `heap`.
//!
//! # Printing
//!
//! A run of print instructions is one call of `Import::Printf` if possible: x0
//! is the format, built with [`format_text`], [`format_const`] and
//! [`format_spec`], and argument k is stored as 8 bytes at sp + 8k. A bool is
//! passed as the address of "true" or "false". `PrintFixed` is a `%.Nf`, but C
//! writes a NaN in its own way, so for that one the format is exchanged for
//! another with `%s` in its place. `PrintVal` of an F64 ends the run and calls
//! `Runtime::PrintF64`, `PrintBytes` ends it and calls `Runtime::PrintBytes`. All of them
//! write through the same `stdout`, which keeps them in order.
pub mod enc;
pub mod x64;
pub mod atomic;
mod r#gen;
mod heap;
mod runtime;

use enc::B;
use pon_ir::*;
use std::io::Write;

/// Messages for trap numbers passed to `Runtime::Panic`, worded as rustc does.
pub const TRAP_MESSAGES: [&str; 10] = [
    "attempt to add with overflow",
    "attempt to subtract with overflow",
    "attempt to multiply with overflow",
    "attempt to divide by zero",
    "attempt to divide with overflow",
    "attempt to calculate the remainder with a divisor of zero",
    "attempt to calculate the remainder with overflow",
    "attempt to shift left with overflow",
    "attempt to shift right with overflow",
    "attempt to negate with overflow",
];
// Indices into `TRAP_MESSAGES`.
pub const T_ADD: u32 = 0;
pub const T_SUB: u32 = 1;
pub const T_MUL: u32 = 2;
pub const T_DIV_ZERO: u32 = 3;
pub const T_DIV: u32 = 4;
pub const T_REM_ZERO: u32 = 5;
pub const T_REM: u32 = 6;
pub const T_SHL: u32 = 7;
pub const T_SHR: u32 = 8;
pub const T_NEG: u32 = 9;

// What `Runtime::FormatF64` / `Runtime::FormatInt` write.
/// `{}` of an F64.
pub const FORMAT_F64: u32 = 0;
/// `{:?}` of an F64.
pub const FORMAT_DEBUG: u32 = 1;
/// `{}` of an F32.
pub const FORMAT_F32: u32 = 2;
/// `{:?}` of an F32.
pub const FORMAT_F32_DEBUG: u32 = 3;
/// u8 to u64 and usize.
pub const FORMAT_UNSIGNED: u32 = 4;
pub const FORMAT_I64: u32 = 5;
/// i8 to i32.
pub const FORMAT_I32: u32 = 6;
pub const FORMAT_BOOL: u32 = 7;
/// An F64 with n digits after the point is `FORMAT_FIXED + n`.
pub const FORMAT_FIXED: u32 = 8;

/// The number for `Inst::Format`.
pub fn format_mode(ty: Ty, debug: bool) -> u32 {
    match ty {
        Ty::F64 if debug => FORMAT_DEBUG,
        Ty::F64 => FORMAT_F64,
        Ty::F32 if debug => FORMAT_F32_DEBUG,
        Ty::F32 => FORMAT_F32,
        Ty::Bool => FORMAT_BOOL,
        Ty::I64 => FORMAT_I64,
        Ty::I8 | Ty::I16 | Ty::I32 => FORMAT_I32,
        _ => FORMAT_UNSIGNED,
    }
}

/// Most values this crate passes to one printf. Not a limit of the convention.
pub const MAX_PRINT_ARGS: u32 = 8;

/// Appends literal text to a printf format.
pub fn format_text(fmt: &mut Vec<u8>, text: &str) {
    for (k, part) in text.as_bytes().split(|&c| c == b'%').enumerate() {
        if k != 0 {
            fmt.extend_from_slice(b"%%");
        }
        fmt.extend_from_slice(part);
    }
}

/// Appends a constant, given as `Inst::Const` stores it, to a printf format.
pub fn format_const(fmt: &mut Vec<u8>, ty: Ty, bits: u64) {
    match ty {
        Ty::Bool => write!(fmt, "{}", bits != 0),
        Ty::F64 => write!(fmt, "{}", f64::from_bits(bits)),
        Ty::F32 => write!(fmt, "{}", f32::from_bits(bits as u32)),
        Ty::I8 => write!(fmt, "{}", bits as i8),
        Ty::I16 => write!(fmt, "{}", bits as i16),
        Ty::I32 => write!(fmt, "{}", bits as i32),
        Ty::I64 => write!(fmt, "{}", bits as i64),
        _ => write!(fmt, "{bits}"),
    }
    .expect("writing to a Vec cannot fail");
}

/// The printf conversion for a value of type `ty`, not F64: printf cannot
/// print those as Rust does.
pub fn format_spec(ty: Ty) -> &'static str {
    match ty {
        Ty::Bool => "%s",
        Ty::I8 | Ty::I16 | Ty::I32 => "%d",
        Ty::U8 | Ty::U16 | Ty::U32 => "%u",
        Ty::I64 => "%lld",
        _ => "%llu",
    }
}

/// Points the branch at index `at` of `code` (b, bl, b.cond, cbz or cbnz) to
/// index `to`. False if it cannot reach.
pub fn patch(code: &mut [u32], at: u32, to: u32) -> bool {
    let word = &mut code[at as usize];
    let delta = to as i32 - at as i32;
    if *word >> 26 & 0x1F == B >> 26 {
        *word = *word & 0xFC00_0000 | delta as u32 & 0x03FF_FFFF;
        (-(1 << 25)..1 << 25).contains(&delta)
    } else {
        *word = *word & 0xFF00_001F | (delta as u32 & 0x7FFFF) << 5;
        (-(1 << 18)..1 << 18).contains(&delta)
    }
}

/// Pure and thread-safe.
///
/// Every `Get` must be preceded by a `Set` of the same local (or read a
/// parameter) on every path from the entry; Rust's initialisation rules
/// guarantee this. Reading an unset local gives an unspecified value.
pub fn compile_fn(f: &IrFn) -> CompiledFn {
    compile_fn_for(f, Platform::host())
}

/// Compile `f` for `platform`.
pub fn compile_fn_for(f: &IrFn, platform: Platform) -> CompiledFn {
    ir_check(f);
    match platform {
        Platform::MacArm64 | Platform::LinuxArm64 => r#gen::compile(f, platform),
        Platform::LinuxX64 | Platform::MacX64 => x64::r#gen::compile(f, platform),
        other => unimplemented!("pon_codegen does not support target {} yet", other.triple()),
    }
}

/// The linker leaves those of the heap out if nothing calls them: this crate calls the system's malloc,
/// `pon_emit` ours.
pub fn runtime() -> Vec<(Runtime, CompiledFn)> {
    runtime_with(Platform::host(), None)
}
/// The same for tests: a panic also writes its message, and a line feed, to the descriptor `fd`. So
/// it differs from anything that a program can print and from any code that it can exit with.
pub fn runtime_reporting(fd: u32) -> Vec<(Runtime, CompiledFn)> {
    runtime_with(Platform::host(), Some(fd))
}

/// Runtime routines for `platform`.
pub fn runtime_for(platform: Platform) -> Vec<(Runtime, CompiledFn)> {
    runtime_with(platform, None)
}

fn runtime_with(platform: Platform, report: Option<u32>) -> Vec<(Runtime, CompiledFn)> {
    match platform {
        Platform::MacArm64 | Platform::LinuxArm64 => {
            let mut all = runtime::all_for(platform, report);
            all.extend(heap::all_for(platform));
            all
        }
        Platform::LinuxX64 | Platform::MacX64 => x64::runtime::all_for(platform, report),
        other => unimplemented!("pon_codegen runtime does not support target {} yet", other.triple()),
    }
}

/// Every value stays in the block that makes it. PON_IRCHECK=FILE: write what does not to FILE; PON_IRDUMP=1: the whole function too.
fn ir_check(f: &IrFn) {
    let Ok(to) = std::env::var("PON_IRCHECK") else { return };
    let mut home = vec![u32::MAX; f.insts.len()];
    for (b, k) in f.blocks.iter().enumerate() { for i in k.start..k.end { home[i as usize] = b as u32; } }
    let mut bad = String::new();
    let uses = |t: String| -> Vec<usize> { t.split("Value(").skip(1).filter_map(|x| x.split(')').next().unwrap().parse().ok()).collect() };
    for (b, k) in f.blocks.iter().enumerate() {
        let mut look = |at: usize, t: String| for v in uses(t.clone()) {
            if v >= home.len() || home[v] != b as u32 || v >= at { bad += &format!("block {b}: {at}: {t} uses {v} of block {}\n", home.get(v).copied().unwrap_or(9999)); }
        };
        for i in k.start..k.end { look(i as usize, format!("{:?}", f.insts[i as usize])); }
        look(usize::MAX, format!("{:?}", k.term));
    }
    if bad.is_empty() { return }
    if std::env::var("PON_IRDUMP").is_ok() {
        for (b, k) in f.blocks.iter().enumerate() { bad += &format!("B{b}:\n"); for i in k.start..k.end { bad += &format!("  {i} {:?}\n", f.insts[i as usize]); } bad += &format!("  {:?}\n", k.term); }
    }
    use std::io::Write;
    let _ = std::fs::OpenOptions::new().create(true).append(true).open(to).unwrap().write_all(format!("fn {} {:?}\n{bad}", f.sym.0, f.strs.first()).as_bytes());
}
