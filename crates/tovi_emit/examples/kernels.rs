//! Speed of the generated code against clang, and speed of compilation.
//! cargo run --release -p tovi_emit --example kernels [-- NAME] [--dump]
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
use common::kernels::{self, Kernel};
use common::load::{Image, Ran};
use tovi_ir::*;
use std::ffi::{CString, c_char, c_int, c_void};
use std::hint::black_box;
use std::time::Instant;

unsafe extern "C" {
    fn dlopen(path: *const c_char, mode: c_int) -> *mut c_void;
    fn dlsym(lib: *mut c_void, name: *const c_char) -> *mut c_void;
}
type Fun = extern "C" fn(u64) -> u64;

const LEVELS: [(&str, &[&str]); 2] = [("clang scalar", &["-O2", "-fno-vectorize", "-fno-slp-vectorize", "-fno-unroll-loops"]), ("clang -O2", &["-O2"])];

fn clang(k: &Kernel, flags: &[&str], n: usize) -> Fun {
    let dir = std::env::temp_dir().join(format!("tovi-kernels-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    // `modpow` divides by a constant it must not see.
    let text = format!("typedef unsigned long long u64;typedef long long s64;typedef unsigned u32;\nu64 M=1000000007;\n{}\n", k.c);
    let (src, lib) = (dir.join(format!("{}.c", k.name)), dir.join(format!("{}{n}.dylib", k.name)));
    std::fs::write(&src, text).unwrap();
    assert!(std::process::Command::new("clang").args(flags).args(["-w", "-shared", "-o"]).arg(&lib).arg(&src).status().unwrap().success());
    if std::env::args().any(|a| a == "--dump") && n == 0 {
        let out = std::process::Command::new("otool").args(["-tv", "-X"]).arg(&lib).output().unwrap();
        println!("--- clang\n{}", String::from_utf8_lossy(&out.stdout));
    }
    let path = CString::new(lib.to_str().unwrap()).unwrap();
    unsafe {
        let h = dlopen(path.as_ptr(), 2);
        assert!(!h.is_null());
        std::mem::transmute(dlsym(h, c"k".as_ptr()))
    }
}

pub fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let dump = args.iter().any(|a| a == "--dump");
    let only = args.iter().find(|a| !a.starts_with("--"));
    let kernels: Vec<Kernel> = kernels::all().into_iter().filter(|k| only.is_none_or(|o| k.name == o)).collect();
    println!("{:<10}{:>10}{:>14}{:>8}{:>14}{:>8}{:>12}", "ms", "tovi", LEVELS[0].0, "ratio", LEVELS[1].0, "ratio", "compile us");
    let mut product = [1f64; 2];
    for k in &kernels {
        let code: Vec<(SymId, CompiledFn)> = k.funcs.iter().map(|f| (f.sym, common::compile(f))).collect();
        if dump { for c in &code { println!("--- tovi\n{}", common::disassemble(&c.1)); } }
        let native = LEVELS.iter().enumerate().map(|(i, l)| clang(k, l.1, i)).collect::<Vec<_>>();
        let image = Image::new(&code, false);
        let mut best = [f64::MAX; 3];
        let mut results = [0; 3];
        for _ in 0..15 {
            for i in 0..3 {
                let start = Instant::now();
                results[i] = if i == 0 { match image.run(k.funcs[0].sym, &k.args).0 { Ran::Value(v) => v, r => panic!("{r:?}") } } else { black_box(native[i - 1])(k.args[0]) };
                best[i] = best[i].min(start.elapsed().as_secs_f64() * 1e3);
            }
        }
        let m = tovi_ssa::interp::mask(k.funcs[0].ret, u64::MAX);
        assert!(results.iter().all(|r| r & m == results[0] & m), "{}: results differ: {results:x?}", k.name);
        let mut us = f64::MAX;
        for _ in 0..20 {
            let start = Instant::now();
            for _ in 0..100 { for f in &k.funcs { black_box(tovi_emit::emit(black_box(f))); } }
            us = us.min(start.elapsed().as_secs_f64() * 1e6 / 100.0);
        }
        println!("{:<10}{:>10.2}{:>14.2}{:>8.2}{:>14.2}{:>8.2}{:>12.1}", k.name, best[0], best[1], best[0] / best[1], best[2], best[0] / best[2], us);
        for i in 0..2 { product[i] *= best[0] / best[i + 1]; }
    }
    let n = 1.0 / kernels.len() as f64;
    println!("geometric mean {:>23} {:>7.2} {:>13} {:>7.2}", "", product[0].powf(n), "", product[1].powf(n));
}
}
