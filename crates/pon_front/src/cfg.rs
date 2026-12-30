//! The conditions of `cfg!(..)`, `#[cfg(..)]` and `#[cfg_attr(..)]`.
use crate::instance::target_platform;
use crate::item::text;
use crate::lex::{Lexer, T};
use pon_ir::Platform;

/// A condition has a bit for each way to build, set if it holds there: a program with `--release`, one without, and the
/// same for tests.
pub const ALWAYS: u8 = 0b1111;
pub const DEBUG: u8 = 0b1010;
pub const TESTS: u8 = 0b1100;

thread_local! { /** The features of the package whose code is read, for `feature = ".."`. */ static FEATURES: std::cell::RefCell<Vec<Box<str>>> = const { std::cell::RefCell::new(vec![]) }; }
thread_local! { /** Was one of them asked for? Only a text for this package says what holds then. */ static FOUND: std::cell::Cell<bool> = const { std::cell::Cell::new(false) }; }
/// Was a feature found since the last time?
pub fn found() -> bool { FOUND.replace(false) }
/// Do this for a package with these features.
pub fn with_features<T>(features: &[Box<str>], f: impl FnOnce() -> T) -> T {
    let old = FEATURES.replace(features.to_vec());
    let is = f();
    FEATURES.set(old);
    is
}

/// Read a condition. The error says why it is none, or none that can be answered.
pub fn condition(lx: &mut Lexer, depth: u32) -> Result<u8, &'static str> {
    const FORM: &str = "expected a condition, such as `unix`, `target_os = \"linux\"`, `not(..)`, `all(..)` or `any(..)`";
    let (of, tok) = (text(lx), lx.tok);
    if matches!(tok, T::True | T::False) { lx.next(); return Ok(if tok == T::True { ALWAYS } else { 0 }) }
    if tok != T::Ident { return Err(FORM) }
    lx.next();
    if is_gated(of) && lx.tok != T::LParen { return Err("stable Rust has no such condition") }
    match lx.tok {
        T::LParen => {
            if !matches!(of, b"not" | b"all" | b"any") { return Err("only `not(..)`, `all(..)` and `any(..)` can have conditions in them") }
            if depth > 20 { return Err("this condition is nested too deeply") }
            lx.next();
            let (mut all, mut any, mut count) = (ALWAYS, 0, 0);
            while lx.tok != T::RParen {
                let part = condition(lx, depth + 1)?;
                (all, any, count) = (all & part, any | part, count + 1);
                if lx.tok == T::Comma { lx.next() } else if lx.tok != T::RParen { return Err("expected `,` or `)`") }
            }
            lx.next();
            match of { b"all" => Ok(all), b"any" => Ok(any), _ if count == 1 => Ok(ALWAYS & !all), _ => Err("`not(..)` takes one condition") }
        }
        T::Eq => {
            lx.next();
            let value = text(lx);
            if lx.tok != T::Str || value[0] == b'b' { return Err("expected a text in quotes behind the `=`") }
            let Some(value) = value.strip_prefix(b"\"").and_then(|v| v.strip_suffix(b"\"")).filter(|v| !v.contains(&b'\\')) else { return Err("write this text in plain quotes, without escapes") };
            lx.next();
            given(of, value).map(|b| if b { ALWAYS } else { 0 })
        }
        _ => word(of),
    }
}

/// Conditions that rustc has, but not on stable, with a value or without: those of rustc 1.100, and whatever else begins
/// with `target_`, as others will.
fn is_gated(of: &[u8]) -> bool {
    match of {
        b"target_os" | b"target_env" | b"target_vendor" | b"target_family" | b"target_arch" | b"target_endian" | b"target_pointer_width" | b"target_abi" | b"target_has_atomic" | b"target_feature" => false,
        b"overflow_checks" | b"ub_checks" | b"contract_checks" | b"sanitize" | b"sanitizer_cfi_generalize_pointers" | b"sanitizer_cfi_normalize_integers" | b"relocation_model"
            | b"fmt_debug" | b"version" | b"emscripten_wasm_eh" => true,
        _ => of.starts_with(b"target_"),
    }
}
fn word(of: &[u8]) -> Result<u8, &'static str> {
    let is_windows = target_platform() == Platform::WinX64;
    Ok(match of {
        b"test" => TESTS,
        b"debug_assertions" => DEBUG,
        b"unix" if !is_windows => ALWAYS,
        b"windows" if is_windows => ALWAYS,
        b"r" | b"not" | b"all" | b"any" | b"accessible" => return Err("this is no condition"),
        // Nobody sets another one.
        _ => 0,
    })
}
/// Is this one of the values of `of`?
fn given(of: &[u8], value: &[u8]) -> Result<bool, &'static str> {
    let (os, env, vendor, is_arm) = match target_platform() {
        Platform::MacArm64 => ("macos", "", "apple", true),
        Platform::MacX64 => ("macos", "", "apple", false),
        Platform::LinuxArm64 => ("linux", "gnu", "unknown", true),
        Platform::LinuxX64 => ("linux", "gnu", "unknown", false),
        Platform::WinX64 => ("windows", "msvc", "pc", false),
    };
    let is = |s: &str| Ok(s.as_bytes() == value);
    match of {
        b"target_os" => is(os),
        b"target_env" => is(env),
        b"target_vendor" => is(vendor),
        b"target_family" => is(if os == "windows" { "windows" } else { "unix" }),
        b"target_arch" => is(if is_arm { "aarch64" } else { "x86_64" }),
        b"target_endian" => is("little"),
        b"target_pointer_width" => is("64"),
        b"target_abi" => is(""),
        b"panic" => is("unwind"),
        b"target_has_atomic" if value == b"128" && !is_arm => Err("this depends on the processor"),
        b"target_has_atomic" => Ok(matches!(value, b"8" | b"16" | b"32" | b"64" | b"128" | b"ptr")),
        b"target_feature" => Err("this depends on the processor"),
        b"feature" => { let is = FEATURES.with_borrow(|all| all.iter().any(|f| f.as_bytes() == value)); if is { FOUND.set(true) } Ok(is) }
        // Names that nobody sets.
        _ => Ok(false),
    }
}
