//! Compile speed, and the speed of the code compared with clang.
//! cargo run --release -p tovi_codegen --example timing [-- --dump]
//!
//! Set TOVI_CLANG=1 to also build the kernels with clang -O0 and -O2.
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
use common::Builder;
use common::load::{Image, Ran};
use tovi_ir::*;
use std::hint::black_box;
use std::time::Instant;

struct Kernel { name: &'static str, f: IrFn, arg: u64, c: &'static str }

/// `while n < limit { body }` over a fresh counter.
fn count_to(b: &mut Builder, ty: Ty, start: i64, limit: Local, body: impl FnOnce(&mut Builder, Local)) {
    let n = b.local(ty);
    let v = b.konst(ty, start);
    b.set(n, v);
    let (header, inside, exit) = (b.block(), b.block(), b.block());
    b.end(Term::Jump(header));
    b.depth += 1;
    b.begin(header);
    let (v, l) = (b.get(n), b.get(limit));
    let c = b.cmp(CmpOp::Lt, ty, v, l);
    b.branch(c, inside, exit);
    b.begin(inside);
    body(b, n);
    let (v, one) = (b.get(n), b.konst(ty, 1));
    let v = b.bin(BinOp::Add, ty, v, one, true);
    b.set(n, v);
    b.end(Term::Jump(header));
    b.depth -= 1;
    b.begin(exit);
}

/// One loop, one branch, about 30 instructions: the typical function.
fn typical(sym: u32) -> IrFn {
    let ty = Ty::I32;
    let mut b = Builder::new(sym, &[ty, ty], ty);
    let total = b.local(ty);
    let zero = b.konst(ty, 0);
    b.set(total, zero);
    count_to(&mut b, ty, 0, Local(0), |b, i| {
        let (then, join) = (b.block(), b.block());
        let (v, three) = (b.get(i), b.konst(ty, 3));
        let v = b.bin(BinOp::Rem, ty, v, three, true);
        let zero = b.konst(ty, 0);
        let c = b.cmp(CmpOp::Eq, ty, v, zero);
        b.branch(c, then, join);
        b.begin(then);
        let (t, v, k) = (b.get(total), b.get(i), b.get(Local(1)));
        let v = b.bin(BinOp::Xor, ty, v, k, false);
        let v = b.bin(BinOp::Xor, ty, t, v, false);
        b.set(total, v);
        b.end(Term::Jump(join));
        b.begin(join);
        let (t, one) = (b.get(total), b.konst(ty, 1));
        let v = b.bin(BinOp::Sub, ty, t, one, true);
        b.set(total, v);
    });
    let v = b.get(total);
    b.ret(v);
    b.finish()
}

fn fib() -> IrFn {
    let ty = Ty::U64;
    let mut b = Builder::new(0, &[ty], ty);
    let (base, rec) = (b.block(), b.block());
    let (n, two) = (b.get(Local(0)), b.konst(ty, 2));
    let c = b.cmp(CmpOp::Lt, ty, n, two);
    b.branch(c, base, rec);
    b.begin(base);
    let n = b.get(Local(0));
    b.ret(n);
    b.begin(rec);
    let mut parts = vec![];
    for k in [1, 2] {
        let (n, k) = (b.get(Local(0)), b.konst(ty, k));
        let n = b.bin(BinOp::Sub, ty, n, k, true);
        parts.push(b.call(0, vec![n], ty));
    }
    let v = b.bin(BinOp::Add, ty, parts[0], parts[1], true);
    b.ret(v);
    b.finish()
}

fn collatz() -> IrFn {
    let ty = Ty::U64;
    let mut b = Builder::new(0, &[ty], ty);
    let steps = b.local(ty);
    let zero = b.konst(ty, 0);
    b.set(steps, zero);
    count_to(&mut b, ty, 1, Local(0), |b, i| {
        let x = b.local(ty);
        let v = b.get(i);
        b.set(x, v);
        let (header, body, even, odd, next, exit) = (b.block(), b.block(), b.block(), b.block(), b.block(), b.block());
        b.end(Term::Jump(header));
        b.depth += 1;
        b.begin(header);
        let (v, one) = (b.get(x), b.konst(ty, 1));
        let c = b.cmp(CmpOp::Ne, ty, v, one);
        b.branch(c, body, exit);
        b.begin(body);
        let (v, two) = (b.get(x), b.konst(ty, 2));
        let v = b.bin(BinOp::Rem, ty, v, two, true);
        let zero = b.konst(ty, 0);
        let c = b.cmp(CmpOp::Eq, ty, v, zero);
        b.branch(c, even, odd);
        b.begin(even);
        let (v, two) = (b.get(x), b.konst(ty, 2));
        let v = b.bin(BinOp::Div, ty, v, two, true);
        b.set(x, v);
        b.end(Term::Jump(next));
        b.begin(odd);
        let (v, three, one) = (b.get(x), b.konst(ty, 3), b.konst(ty, 1));
        let v = b.bin(BinOp::Mul, ty, v, three, true);
        let v = b.bin(BinOp::Add, ty, v, one, true);
        b.set(x, v);
        b.end(Term::Jump(next));
        b.begin(next);
        let (v, one) = (b.get(steps), b.konst(ty, 1));
        let v = b.bin(BinOp::Add, ty, v, one, true);
        b.set(steps, v);
        b.end(Term::Jump(header));
        b.depth -= 1;
        b.begin(exit);
    });
    let v = b.get(steps);
    b.ret(v);
    b.finish()
}

/// Nested loops around a hash step with wrapping arithmetic.
fn mix() -> IrFn {
    let ty = Ty::U64;
    let mut b = Builder::new(0, &[ty], ty);
    let h = b.local(ty);
    let seed = b.konst(ty, 0x9E37);
    b.set(h, seed);
    count_to(&mut b, ty, 0, Local(0), |b, i| {
        count_to(b, ty, 0, Local(0), |b, j| {
            for (op, by) in [(BinOp::Shl, 13), (BinOp::Shr, 7), (BinOp::Shl, 17)] {
                let (x, y, by) = (b.get(h), b.get(h), b.konst(ty, by));
                let v = b.bin(op, ty, y, by, true);
                let v = b.bin(BinOp::Xor, ty, x, v, false);
                b.set(h, v);
            }
            let (x, i, j) = (b.get(h), b.get(i), b.get(j));
            let v = b.bin(BinOp::Mul, ty, i, j, false);
            let v = b.bin(BinOp::Add, ty, x, v, false);
            b.set(h, v);
        });
    });
    let v = b.get(h);
    b.ret(v);
    b.finish()
}

fn sequential_calls(n: usize) -> IrFn {
    let mut b = Builder::new(0, &[], Ty::U64);
    let total = b.local(Ty::U64);
    let zero = b.konst(Ty::U64, 0);
    b.set(total, zero);
    for k in 0..n {
        let l = b.local(Ty::U64);
        let k = b.konst(Ty::U64, k as i64);
        let v = b.call(common::load::CLOBBER1, vec![k], Ty::U64);
        b.set(l, v);
        let (t, v) = (b.get(total), b.get(l));
        let t = b.bin(BinOp::Add, Ty::U64, t, v, true);
        b.set(total, t);
    }
    let t = b.get(total);
    b.ret(t);
    b.finish()
}

fn compile_time(name: &str, f: &IrFn, rounds: u32) {
    let mut best = f64::MAX;
    for _ in 0..7 {
        let start = Instant::now();
        for _ in 0..rounds {
            black_box(tovi_codegen::compile_fn(black_box(f)));
        }
        best = best.min(start.elapsed().as_secs_f64() / rounds as f64);
    }
    let words = tovi_codegen::compile_fn(f).code.arm64().len();
    println!(
        "{name:<28}{:>8} IR {:>8} words {:>10.2} us {:>7.1} ns/IR",
        f.insts.len(),
        words,
        best * 1e6,
        best * 1e9 / f.insts.len() as f64
    );
}

pub fn main() {
    let dump = std::env::args().any(|a| a == "--dump");
    println!("Compile time, best of 7");
    compile_time("typical", &typical(0), 20_000);
    compile_time("fib", &fib(), 20_000);
    compile_time("collatz", &collatz(), 20_000);
    for n in [300, 3000, 30_000] {
        compile_time(&format!("{n} calls in a row"), &sequential_calls(n), 200_000 / n as u32);
    }
    let program: Vec<IrFn> = (0..3000).map(typical).collect();
    let mut best = f64::MAX;
    for _ in 0..20 {
        let start = Instant::now();
        let out: Vec<CompiledFn> = program.iter().map(tovi_codegen::compile_fn).collect();
        best = best.min(start.elapsed().as_secs_f64());
        black_box(out);
    }
    println!("3000 typical functions, one thread, results kept: {:.2} ms", best * 1e3);

    let kernels = [
        Kernel {
            name: "typical",
            f: typical(0),
            arg: 100_000_000,
            c: "int k(int n,int k1){int t=0;for(int i=0;i<n;i=ck_add(i,1)){if(i%3==0)t^=i^k1;t=ck_sub(t,1);}return t;}",
        },
        Kernel {
            name: "fib",
            f: fib(),
            arg: 38,
            c: "u64 k(u64 n){if(n<2)return n;return uck_add(k(uck_sub(n,1)),k(uck_sub(n,2)));}",
        },
        Kernel {
            name: "collatz",
            f: collatz(),
            arg: 1_000_000,
            c: "u64 k(u64 n){u64 s=0;for(u64 i=1;i<n;i=uck_add(i,1)){u64 x=i;while(x!=1){if(x%2==0)x=x/2;else x=uck_add(uck_mul(x,3),1);s=uck_add(s,1);}}return s;}",
        },
        Kernel {
            name: "mix",
            f: mix(),
            arg: 10_000,
            c: "u64 k(u64 n){u64 h=0x9E37;for(u64 i=0;i<n;i=uck_add(i,1))for(u64 j=0;j<n;j=uck_add(j,1)){h^=h<<13;h^=h>>7;h^=h<<17;h+=i*j;}return h;}",
        },
    ];
    println!("\nRun time in ms, best of 5");
    for k in &kernels {
        let c = tovi_codegen::compile_fn(&k.f);
        if dump {
            println!("{}", common::disassemble(&c));
        }
        let image = Image::new(&[(SymId(0), c)], false);
        let args = [k.arg, 5];
        let mut best = f64::MAX;
        for _ in 0..5 {
            let start = Instant::now();
            let (ran, _) = image.run(&k.f, &args[..k.f.param_count as usize]);
            best = best.min(start.elapsed().as_secs_f64() * 1e3);
            if !matches!(ran, Ran::Value(_)) {
                println!("{}: {ran:?}", k.name);
                break;
            }
        }
        print!("{:<12} tovi {best:>8.1}", k.name);
        if std::env::var_os("TOVI_CLANG").is_some() {
            for level in ["-O0", "-O1", "-O2"] {
                print!("   clang {level} {:>8.1}", clang(k, level));
            }
        }
        println!();
    }
}

fn clang(k: &Kernel, level: &str) -> f64 {
    let dir = std::env::temp_dir().join(format!("tovi-timing-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let macros = [("ck_add", "add", "int"), ("ck_sub", "sub", "int"), ("uck_add", "add", "u64"), ("uck_sub", "sub", "u64"), ("uck_mul", "mul", "u64")]
        .map(|(name, op, ty)| format!("#define {name}(a,b) ({{{ty} r_;if(__builtin_{op}_overflow(({ty})(a),({ty})(b),&r_))__builtin_trap();r_;}})\n"))
        .concat();
    let second = if k.f.param_count == 2 { ",5" } else { "" };
    let source = format!(
        "#include <stdio.h>\n#include <time.h>\ntypedef unsigned long long u64;\n{macros}__attribute__((noinline)) {}\n\
         int main(void){{double best=1e9;volatile u64 n={};for(int r=0;r<5;r++){{u64 a=clock_gettime_nsec_np(CLOCK_UPTIME_RAW);\
         volatile u64 v=k(n{second});(void)v;double t=(clock_gettime_nsec_np(CLOCK_UPTIME_RAW)-a)/1e6;if(t<best)best=t;}}printf(\"%f\",best);}}\n",
        k.c, k.arg
    );
    let (src, exe) = (dir.join("k.c"), dir.join("k"));
    std::fs::write(&src, source).unwrap();
    let ok = std::process::Command::new("clang").args([level, "-w", "-o"]).arg(&exe).arg(&src).status().unwrap();
    assert!(ok.success());
    let out = std::process::Command::new(&exe).output().unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    String::from_utf8(out.stdout).unwrap().parse().unwrap()
}
}
