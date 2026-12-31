//! Whole .tovi programs through the optimizer and this back end, against rustc
//! on the same source, with and without overflow checks.
//! cargo run --release -p tovi_emit --example programs [-- NAME] [--dump] [--ssa]
#[cfg(not(target_arch = "aarch64"))]
fn main() {}

#[cfg(target_arch = "aarch64")]
#[path = "../tests/common/mod.rs"]
mod common;
#[cfg(target_arch = "aarch64")]
fn main() { aarch64::main(); }

#[cfg(target_arch = "aarch64")]
mod aarch64 {
use super::common;
use common::load::Image;
use common::source;
use tovi_ir::*;
use std::ffi::{CString, c_char, c_int, c_void};
use std::time::Instant;

unsafe extern "C" {
    fn dlopen(path: *const c_char, mode: c_int) -> *mut c_void;
    fn dlsym(lib: *mut c_void, name: *const c_char) -> *mut c_void;
    fn dup(fd: c_int) -> c_int;
    fn dup2(a: c_int, b: c_int) -> c_int;
    fn open(path: *const c_char, mode: c_int, ...) -> c_int;
}

fn rustc(name: &str, src: &str, checks: bool, scalar: bool) -> extern "C" fn() {
    let dir = std::env::temp_dir().join(format!("tovi-programs-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let (file, lib) = (dir.join(format!("{name}.rs")), dir.join(format!("{name}{checks}{scalar}.dylib")));
    std::fs::write(&file, format!("{src}\n#[unsafe(no_mangle)] pub extern \"C\" fn tovi_run() {{ main() }}\n")).unwrap();
    let mut c = std::process::Command::new("rustc");
    c.args(["--edition=2024", "-Awarnings", "--crate-type=cdylib", "-Copt-level=3", "-Cpanic=abort"]);
    if checks { c.arg("-Coverflow-checks=on"); }
    if scalar { c.args(["-Cno-vectorize-loops", "-Cno-vectorize-slp", "-Cllvm-args=-unroll-threshold=0"]); }
    assert!(c.arg("-o").arg(&lib).arg(&file).status().unwrap().success());
    if std::env::args().any(|a| a == "--dump") && !scalar {
        let out = std::process::Command::new("sh").arg("-c").arg(format!("otool -tv -X {} | awk '/^_|^[^ \\t]/{{p=/{name}/||/tovi_run/}} p' | head -400", lib.display())).output().unwrap();
        println!("--- rustc checks {checks}\n{}", String::from_utf8_lossy(&out.stdout));
    }
    let path = CString::new(lib.to_str().unwrap()).unwrap();
    unsafe {
        let h = dlopen(path.as_ptr(), 2);
        assert!(!h.is_null());
        std::mem::transmute(dlsym(h, c"tovi_run".as_ptr()))
    }
}

fn quiet<T>(f: impl FnOnce() -> T) -> T {
    use std::io::Write;
    std::io::stdout().flush().unwrap();
    unsafe {
        let (old, null) = (dup(1), open(c"/dev/null".as_ptr(), 1));
        dup2(null, 1);
        let r = f();
        dup2(old, 1);
        r
    }
}

pub fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let flag = |s: &str| args.iter().any(|a| a == s);
    let only = args.iter().find(|a| !a.starts_with("--"));
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/programs");
    let mut files: Vec<_> = std::fs::read_dir(dir).unwrap().map(|e| e.unwrap().path()).collect();
    files.sort();
    for checks in [false, true] {
        println!("{}\n{:<10}{:>9}{:>9}{:>14}{:>8}{:>9}{:>8}{:>9}{:>9}", if checks { "\noverflow checks, ms" } else { "wrapping, ms" }, "", "tovi", "tier 1", "rustc scalar", "ratio", "rustc", "ratio", "opt us", "emit us");
        let (mut product, mut n) = ([1f64; 2], 0);
        for file in &files {
            let name = file.file_stem().unwrap().to_str().unwrap();
            if only.is_some_and(|o| o != name) { continue; }
            let text = std::fs::read_to_string(file).unwrap();
            let s = source::lower(&text);
            let funcs = s.optimized(checks);
            let code: Vec<(SymId, CompiledFn)> = funcs.iter().map(|f| (f.sym, common::compile(f))).collect();
            if flag("--ssa") { for f in &funcs { println!("{}", common::show(f)); } }
            if flag("--dump") { for (c, n) in code.iter().zip(&s.names) { println!("--- tovi {n} checks {checks}\n{}", common::disassemble(&c.1)); } }
            let first: Vec<(SymId, CompiledFn)> = s.ir.iter().map(|f| (f.sym, tovi_codegen::compile_fn(f))).collect();
            let native = [rustc(name, &text, checks, true), rustc(name, &text, checks, false)];
            let mut best = [f64::MAX; 4];
            for _ in 0..7 {
                for (i, best) in best.iter_mut().enumerate() {
                    let t = match i {
                        0 | 1 => { let image = Image::new(if i == 0 { &code } else { &first }, false); let t = Instant::now(); image.run(s.main(), &[]); t.elapsed() }
                        _ => quiet(|| { let t = Instant::now(); native[i - 2](); t.elapsed() }),
                    };
                    *best = best.min(t.as_secs_f64() * 1e3);
                }
            }
            let mut us = [f64::MAX; 2];
            for _ in 0..50 {
                let t = Instant::now();
                let funcs = s.optimized(checks);
                us[0] = us[0].min(t.elapsed().as_secs_f64() * 1e6);
                let t = Instant::now();
                for f in &funcs { std::hint::black_box(tovi_emit::emit(f)); }
                us[1] = us[1].min(t.elapsed().as_secs_f64() * 1e6);
            }
            println!("{name:<10}{:>9.2}{:>9.2}{:>14.2}{:>8.2}{:>9.2}{:>8.2}{:>9.1}{:>9.1}", best[0], best[1], best[2], best[0] / best[2], best[3], best[0] / best[3], us[0], us[1]);
            for i in 0..2 { product[i] *= best[0] / best[i + 2]; }
            n += 1;
        }
        println!("geometric mean {:>34.2} {:>16.2}", product[0].powf(1.0 / n as f64), product[1].powf(1.0 / n as f64));
    }
}
}
