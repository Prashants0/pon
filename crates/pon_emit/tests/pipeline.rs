//! The optimizer and this back end together, on random programs in the first
//! tier's representation, against the interpreter for that. The programs come
//! from the generators of both the first tier and the optimizer.
//! PON_SEEDS, PON_SURVEY and PON_SHOW as in random.rs.
#![cfg(target_arch = "aarch64")]
mod common;
#[path = "../../pon_codegen/tests/common/mod.rs"]
mod ir;
#[path = "../../pon_opt/tests/common/random.rs"]
mod shapes;
use common::Seed;
use common::load::{Image, Ran, fn_line};
use ir::random;
use pon_ir::*;
use pon_opt::{Options, optimize};
use pon_ssa::interp::{Stop, same};
use pon_ssa::ir::Interp;

/// For `shapes`.
fn mask(ty: Ty) -> u64 { pon_ssa::interp::mask(ty, !0) }

/// Functions, and calls that can be made from outside.
type Program = (Vec<IrFn>, Vec<(usize, Vec<u64>)>);

fn program(seed: u64) -> Program {
    if seed % 2 == 0 {
        let p = random::program(seed);
        let mut r = random::Rng(!seed);
        let whole: Vec<usize> = (0..p.funcs.len()).filter(|&i| p.sigs[i].refs.iter().all(|r| r.is_none())).collect();
        let calls = whole.iter().flat_map(|&i| [i; 4]).map(|i| (i, p.sigs[i].params.iter().map(|&t| random::value(&mut r, t)).collect())).collect();
        let mut funcs = p.funcs;
        // CLOBBER1 and CLOBBER8 are hooks of the loader.
        funcs.extend(ir::load::clobbers().pop());
        (funcs, calls)
    } else {
        let p = shapes::program(seed);
        let last = p.funcs.len() - 1;
        let calls = shapes::inputs(&mut shapes::Rng(!seed), &p.sigs[last], 6).into_iter().map(|a| (last, a)).collect();
        (p.funcs, calls)
    }
}

fn check(seed: u64, survey: bool) -> [usize; 3] {
    let _seed = Seed::new(seed);
    let (funcs, calls) = program(seed);
    // The first tier always checks overflow.
    let checks = seed % 3 != 0;
    let mut texts = String::new();
    let mut optimized = vec![];
    for f in &funcs {
        optimized.push(optimize(f, &|s| funcs.iter().find(|f| f.sym == s), Options { overflow_checks: checks, ..Options::default() }).func);
    }
    let compiled: Vec<(SymId, CompiledFn)> = funcs.iter().enumerate().map(|(i, f)| {
        if checks && (seed as usize / 2 + i) % 4 == 0 { return (f.sym, pon_codegen::compile_fn(f)); }
        texts += &format!("{}\n", common::show(&optimized[i]));
        (f.sym, common::compile(&optimized[i]))
    }).collect();
    if std::env::var_os("PON_SHOW").is_some() { for (_, c) in &compiled { texts += &common::disassemble(c); } eprintln!("{texts}"); }
    let image = Image::new(&compiled, false);
    let mut all = funcs.clone();
    all.extend(ir::load::clobbers().into_iter().take(2));
    let mut count = [0; 3];
    for (i, args) in &calls {
        let f = &funcs[*i];
        let mut m = Interp::new(&all, checks, 50_000);
        let want = match m.call(f.sym, args) {
            Ok(v) => Ran::Value(same(f.ret, v)),
            Err(Stop::Panic(message, loc)) => Ran::Panic { message, line: fn_line(loc.func) + loc.pos.line, col: loc.pos.col },
            Err(Stop::Exit(code)) => Ran::Exit(code),
            Err(Stop::Limit) => { count[2] += 1; continue }
            Err(Stop::Broken(e)) => panic!("the program itself is wrong: {e}"),
        };
        count[matches!(want, Ran::Panic { .. }) as usize] += 1;
        let (got, out) = common::native_of(&image, f.sym, &f.locals[..args.len()], f.ret, args);
        let out = String::from_utf8_lossy(&out);
        let text = format!("{}|{}", m.state.stdout, m.state.stderr);
        if got != want || out != text {
            if survey { println!("WRONG RESULT {} instructions, seed {seed}", funcs.iter().map(|f| f.insts.len()).sum::<usize>()); return count; }
            let ssa = common::expected(&common::with_helpers(&optimized), f.sym, args, 1_000_000);
            let whose = if ssa == Some((want.clone(), text.clone().into_bytes())) { "a back end" } else { "the optimizer" };
            panic!("seed {seed} fn {:?} args {args:x?}, {whose} is wrong\nexpected {want:x?} {:?}\n     got {got:x?} {out:?}", f.sym, text);
        }
    }
    count
}

/// The example programs print the same from both tiers and from both together.
#[test]
fn programs_agree() {
    for file in std::fs::read_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/programs")).unwrap() {
        let s = common::source::lower(&std::fs::read_to_string(file.unwrap().path()).unwrap());
        let first: Vec<(SymId, CompiledFn)> = s.ir.iter().map(|f| (f.sym, pon_codegen::compile_fn(f))).collect();
        let want = Image::new(&first, false).run(s.main(), &[]);
        assert!(matches!(want.0, Ran::Value(_)) && !want.1.is_empty());
        for checks in [false, true] {
            let mut code: Vec<(SymId, CompiledFn)> = s.optimized(checks).iter().map(|f| (f.sym, common::compile(f))).collect();
            assert_eq!(Image::new(&code, false).run(s.main(), &[]).1, want.1);
            for (c, f) in code.iter_mut().zip(first.iter()).step_by(2) { *c = f.clone(); }
            assert_eq!(Image::new(&code, false).run(s.main(), &[]).1, want.1);
        }
    }
}

#[test]
fn random_programs() {
    // Some have several big arrays in a frame, which test threads have no room for.
    std::thread::Builder::new().stack_size(64 << 20).spawn(run).unwrap().join().unwrap();
}

fn run() {
    let seeds = std::env::var("PON_SEEDS").unwrap_or(if cfg!(debug_assertions) { "0..1000" } else { "0..3000" }.into());
    let survey = std::env::var_os("PON_SURVEY").is_some();
    let (a, b) = seeds.split_once("..").unwrap();
    let mut total = [0; 3];
    for seed in a.parse::<u64>().unwrap()..b.parse().unwrap() {
        for (t, n) in total.iter_mut().zip(check(seed, survey)) { *t += n; }
    }
    println!("{} runs returned, {} panicked, {} skipped", total[0], total[1], total[2]);
    // A few seeds, to look at a failure, need not cover anything.
    if b.parse::<u64>().unwrap() - a.parse::<u64>().unwrap() >= 1000 { assert!(total[0] > total[2] && total[1] > 0); }
}

#[test]
fn packets_and_tails() {
    let mut rng = shapes::Rng(17329);
    let mut cases = vec![];
    for ty in ["i32", "u32", "u64", "f32", "f64"] {
        let mut exprs = vec!["x".to_string(), "a[i]".to_string()];
        for op in ["+", "-", "*", "/", "&", "|", "^"] {
            let flt = matches!(ty, "f32" | "f64");
            if (op == "*" && ty == "u64") || (op == "/" && !flt) || ("&|^".contains(op) && flt) { continue }
            exprs.push(format!("a[i] {op} b[i]"));
        }
        for expr in exprs {
            cases.push(format!("fn f(seed: u64, n: usize) -> {ty} {{
                let x = seed as {ty};
                let mut a = [0 as {ty}; 33];
                let mut b = [0 as {ty}; 33];
                let mut c = [0 as {ty}; 33];
                for i in 0..33 {{ a[i] = seed.wrapping_mul(i as u64 + 3) as {ty}; b[i] = (i + 7) as {ty}; }}
                for i in 0..n {{ c[i] = {expr}; }}
                let mut s = 0 as {ty};
                for i in 0..33 {{ s = s * (7 as {ty}) + c[i]; }}
                s
            }}"));
        }
    }
    for ty in ["i32", "u32", "i64", "u64"] {
        let mut exprs = vec![("s + a[i]".into(), ty)];
        if matches!(ty, "i32" | "u32") { exprs.extend([("s.min(a[i])".into(), ty), ("s.max(a[i])".into(), ty)]) }
        if ty == "u32" { exprs.push(("s + a[i] as u64".into(), "u64")) }
        for op in ["==", "!=", "<", ">", "<=", ">="] { exprs.push((format!("s + (a[i] {op} x) as usize"), "usize")) }
        for (expr, out) in exprs {
            cases.push(format!("fn f(seed: u64, n: usize) -> {out} {{
                let x = seed as {ty};
                let mut a = [0 as {ty}; 33];
                for i in 0..33 {{ a[i] = seed.wrapping_mul(i as u64 + 1) as {ty}; }}
                let mut s = seed as {out};
                for i in 0..n {{ s = {expr}; }}
                s
            }}"));
        }
    }
    for ty in ["u8", "i8", "u16", "i16", "u32", "i32", "i64", "u64", "usize", "f32", "f64"] {
        let expr = if matches!(ty, "f32" | "f64") { "(a[i] + x) * (a[i] - x)" } else { "(a[i] + x) ^ (a[i] - x)" };
        cases.push(format!("fn f(seed: u64, n: usize) -> {ty} {{
            let x = seed as {ty};
            let mut a = [0 as {ty}; 81];
            for i in 0..81 {{ a[i] = (i + 1) as {ty}; }}
            for i in 0..n {{ a[i] = {expr}; }}
            let mut s = 0 as {ty};
            for i in 0..81 {{ s = s * (3 as {ty}) + a[i]; }}
            s
        }}"));
    }
    for body in ["for i in 0..n { s += (a[i] + i) ^ (a[i] + seed); }",
                 "for w in a.windows(3) { s += (w[0] + w[2]) ^ (w[1] + seed); }"] {
        cases.push(format!("fn f(seed: usize, n: usize) -> usize {{
            let mut a = [0usize; 84];
            for i in 0..84 {{ a[i] = i * seed; }}
            let mut s = seed;
            {body}
            s
        }}"));
    }
    for src in cases {
        let s = common::source::lower(&src);
        let fs = s.optimized(false);
        let f = &fs[0];
        assert!(f.nodes.iter().any(|n| matches!(n.op, pon_ssa::Op::Packet { .. } | pon_ssa::Op::Vector { .. })), "{src}\n{}", pon_opt::print(f));
        let image = Image::new(&[(f.sym, common::compile(f))], false);
        let all = common::with_helpers(&fs);
        for n in (0..=40).chain([64, 65, 79, 80, 81, 82]) {
            let args = [rng.next(), n];
            let mut ir = Interp::new(&s.ir, false, 50_000);
            let want = match ir.call(f.sym, &args) {
                Ok(v) => Ran::Value(same(f.ret, v)),
                Err(Stop::Panic(message, loc)) => Ran::Panic { message, line: fn_line(loc.func) + loc.pos.line, col: loc.pos.col },
                e => panic!("{e:?}"),
            };
            assert_eq!(common::expected(&all, f.sym, &args, 50_000).unwrap().0, want, "{src} {args:?}");
            assert_eq!(common::native(&image, f, &args).0, want, "{src} {args:?}");
        }
    }
}

#[test]
fn widening_sums() {
    let mut rng = shapes::Rng(148093);
    // The instruction that adds two packets up in lanes of twice the size
    let pairs = |small: &str| 0x4e206bfe | ((small.starts_with('u') as u32) << 29) | (small[1..].parse::<u32>().unwrap().ilog2() - 3) << 22;
    let small = [("u8", 211), ("i8", 211), ("u16", 111), ("i16", 111), ("u32", 193), ("i32", 97)];
    for (lane, len, out) in small.iter().flat_map(|&(l, n)| ["u64", "usize", "i64", "u32", "i32"].map(|o| (l, n, o))).filter(|&(l, _, o)| !(l.ends_with("32") && o.ends_with("32"))) {
        // Many of the largest and smallest numbers: added up they need all bits of the lanes in between.
        let s = common::source::lower(&format!("fn f(seed: u64, n: usize) -> {out} {{
            let mut a = [0{lane}; {len}];
            for i in 0..{len} {{ a[i] = (seed.wrapping_mul(i as u64 + 1) >> 17) as {lane}; if seed % 4 == 1 {{ a[i] = {lane}::MAX; }} if seed % 4 == 2 {{ a[i] = {lane}::MIN; }} }}
            let mut sum = seed as {out};
            for i in 0..n {{ sum = sum.wrapping_add(a[i] as {out}); }}
            sum
        }}"));
        let fs = s.optimized(false);
        let f = &fs[0];
        let code = common::compile(f);
        let image = Image::new(&[(f.sym, code.clone())], false);
        let all = common::with_helpers(&fs);
        for n in (0..=20).chain(30..=68).chain([len - 1, len, len + 1]).chain((0..24).map(|_| rng.next() % (len + 5)).collect::<Vec<_>>()) {
            let args = [rng.next(), n];
            let mut ir = Interp::new(&s.ir, false, 50_000);
            let want = match ir.call(f.sym, &args) {
                Ok(v) => Ran::Value(v),
                Err(Stop::Panic(message, loc)) => Ran::Panic { message, line: fn_line(loc.func) + loc.pos.line, col: loc.pos.col },
                e => panic!("{e:?}"),
            };
            assert_eq!(common::expected(&all, f.sym, &args, 50_000).unwrap().0, want, "{lane} {out} {args:?}");
            assert_eq!(common::native(&image, f, &args).0, want, "{lane} {out} {args:?}");
        }
        assert!(code.code.arm64().contains(&pairs(lane)), "{lane} {out}");
    }
}

#[test]
fn byte_counts() {
    let mut rng = shapes::Rng(57342);
    // 64 bytes in each turn, then 16, then one. The array ends where the longest loop does, so nothing may be read beyond it.
    let signs = ["==", "!=", "<", "<=", ">", ">="].map(|op| [format!("sum += (a[i] {op} key) as u64;"), format!("if (a[i] as i8) {op} (key as i8) {{ sum += 1; }}")]);
    for expr in signs.iter().flatten().map(|s| &**s).chain(["if a[i] == key { sum += 1; }", "if a[i] != 44 { sum += 1; }", "if a[i] as i8 >= -64 { sum += 1; }", "if key > a[i] { sum += 1; }"]) {
        let src = format!("fn f(seed: u64, n: usize, key: u8) -> u64 {{
            let mut a = [0u8; 211];
            for i in 0..211 {{ a[i] = (seed.wrapping_mul(i as u64 + 1) >> 13) as u8; }}
            for i in 60..90 {{ a[i] = key; }}
            let mut sum = seed;
            for i in 0..n {{ {expr} }}
            sum
        }}");
        let s = common::source::lower(&src);
        let fs = s.optimized(false);
        let f = &fs[0];
        assert!(f.nodes.iter().any(|n| matches!(n.op, pon_ssa::Op::Packet { lane: Ty::U8 | Ty::I8, .. })), "{src}\n{}", pon_opt::print(f));
        let image = Image::new(&[(f.sym, common::compile(f))], false);
        let all = common::with_helpers(&fs);
        for n in (0..=70).chain([79, 80, 81, 82, 96, 97, 98, 127, 128, 129, 130, 144, 145, 146, 192, 193, 194, 195, 209, 210, 211, 212]) {
            let seed = rng.next();
            let args = [seed, n, (seed >> 13) & 255];
            let mut ir = Interp::new(&s.ir, false, 50_000);
            let want = match ir.call(f.sym, &args) {
                Ok(v) => Ran::Value(v),
                Err(Stop::Panic(message, loc)) => Ran::Panic { message, line: fn_line(loc.func) + loc.pos.line, col: loc.pos.col },
                e => panic!("{e:?}"),
            };
            assert_eq!(common::expected(&all, f.sym, &args, 50_000).unwrap().0, want, "{args:?}");
            assert_eq!(common::native(&image, f, &args).0, want, "{args:?}");
        }
    }
}

#[test]
fn word_counts() {
    let mut rng = shapes::Rng(57343);
    for (ty, op) in ["i32", "u32"].into_iter().flat_map(|t| ["==", "!=", "<", "<=", ">", ">="].map(|o| (t, o))) {
        let src = format!("fn f(seed: u64, n: usize, key: u32) -> u64 {{
            let mut a = [0 as {ty}; 97];
            for i in 0..97 {{ a[i] = (seed.wrapping_mul(i as u64 + 1) >> 13) as {ty}; }}
            for i in 40..50 {{ a[i] = key as {ty}; }}
            let mut sum = seed;
            for i in 0..n {{ sum += (a[i] {op} key as {ty}) as u64; }}
            sum
        }}");
        let s = common::source::lower(&src);
        let fs = s.optimized(false);
        let f = &fs[0];
        assert!(f.nodes.iter().any(|n| matches!(n.op, pon_ssa::Op::Packet { lane: Ty::I32 | Ty::U32, .. })), "{}", pon_opt::print(f));
        let image = Image::new(&[(f.sym, common::compile(f))], false);
        let all = common::with_helpers(&fs);
        for n in 0..100 {
            let seed = rng.next();
            let args = [seed, n, seed >> 13 & 0xFFFF_FFFF];
            let mut ir = Interp::new(&s.ir, false, 50_000);
            let want = match ir.call(f.sym, &args) {
                Ok(v) => Ran::Value(v),
                Err(Stop::Panic(message, loc)) => Ran::Panic { message, line: fn_line(loc.func) + loc.pos.line, col: loc.pos.col },
                e => panic!("{e:?}"),
            };
            assert_eq!(common::expected(&all, f.sym, &args, 50_000).unwrap().0, want, "{args:?}");
            assert_eq!(common::native(&image, f, &args).0, want, "{args:?}");
        }
    }
}

#[test]
fn vector_expressions() {
    use pon_ssa::Lane::*;
    let check = |src: String, token| {
        let s = common::source::lower(&src);
        let fs = s.optimized(false);
        let f = &fs[0];
        assert!(f.nodes.iter().any(|n| matches!(n.op, pon_ssa::Op::Vector { e, .. } if e.0.contains(&token))), "{src}\n{}", pon_opt::print(f));
        let image = Image::new(&[(f.sym, common::compile(f))], false);
        let all = common::with_helpers(&fs);
        for n in [0, 7, 8, 9, 15, 16, 17, 23, 31, 32, 33, 65, 70] {
            let args = [177, n];
            let v = Interp::new(&s.ir, false, 50_000).call(f.sym, &args).unwrap();
            let want = Ran::Value(same(f.ret, v));
            assert_eq!(common::expected(&all, f.sym, &args, 50_000).unwrap().0, want, "{src} {n}");
            assert_eq!(common::native(&image, f, &args).0, want, "{src} {n}");
        }
    };
    for t in ["u8", "i8", "u16", "i16", "u32", "i32", "u64", "i64", "usize", "f32", "f64"] {
        for (op, token) in [("+", Add), ("-", Sub), ("*", Mul), ("/", Div), ("&", And), ("|", Or), ("^", Xor)] {
            let flt = matches!(t, "f32" | "f64");
            if token == Mul && matches!(t, "u64" | "i64" | "usize") { continue }
            if token == Div && !flt || matches!(token, And | Or | Xor) && flt { continue }
            check(format!("fn f(seed: u64, n: usize) -> {t} {{
                let x = seed as {t};
                let y = (seed / 7 + 1) as {t};
                let mut a = [0 as {t}; 70];
                for i in 0..70 {{ a[i] = (i * 37 + 19) as {t}; }}
                for i in 0..n {{ a[i] = (a[i] {op} x) + y; }}
                let mut s = 0 as {t};
                for i in 0..70 {{ s = s * (3 as {t}) + a[i]; }}
                s
            }}"), token);
        }
    }
    check("fn f(seed: u64, n: usize) -> u64 {
        let mut a = [0u64; 70]; let mut b = a; let mut c = a;
        for i in 0..70 { a[i] = seed + i as u64; b[i] = i as u64 * 7; c[i] = i as u64 * 11; }
        let mut s = seed;
        for i in 0..n { s += (a[i] ^ b[i]) + c[i]; }
        s
    }".into(), C);
    // Keep more than 23 distinct doubles live across a packet loop.
    let mut src = String::from("fn f(seed: u64, n: usize) -> f64 {
        let mut a = [0.0; 70];
        for i in 0..70 { a[i] = (seed + i as u64) as f64; }");
    for i in 0..30 { src += &format!("let x{i} = a[{i}];"); }
    src += "for i in 0..n { a[i] = (a[i] + x0) * x1; } let mut s = a[0];";
    for i in 0..30 { src += &format!("s += x{i};"); }
    src += "s }";
    check(src, ScalarC);
    // Float sums must not be reassociated into vector reductions.
    for t in ["f32", "f64"] {
        let s = common::source::lower(&format!("fn f(n: usize) -> {t} {{
            let mut a = [0.0 as {t}; 64];
            for i in 0..64 {{ a[i] = if i % 2 == 0 {{ 1e20 as {t} }} else {{ -(1e20 as {t}) + (i as {t}) * 0.25 }}; }}
            let mut s = 0.0 as {t};
            for i in 0..n {{ s += a[i]; }}
            s
        }}"));
        let fs = s.optimized(false);
        let f = &fs[0];
        assert!(!f.nodes.iter().any(|n| matches!(n.op, pon_ssa::Op::Vector { store: false, .. } | pon_ssa::Op::Packet { kind: pon_ssa::Packet::Sum, .. })), "{}", pon_opt::print(f));
        let image = Image::new(&[(f.sym, common::compile(f))], false);
        let want = Ran::Value(same(f.ret, Interp::new(&s.ir, false, 50_000).call(f.sym, &[64]).unwrap()));
        assert_eq!(common::native(&image, f, &[64]).0, want);
    }
}

#[test]
fn arm64_exclusive_and_lse() {
    use AtomicOp::*;
    for ty in [Ty::I8, Ty::U8, Ty::I16, Ty::U16, Ty::I32, Ty::U32, Ty::I64, Ty::U64] {
        for op in [Swap, CompareExchange, Add, Sub, And, Nand, Or, Xor, Min, Max] {
            let mut b = ir::Builder::new(1, &[Ty::Usize, ty], ty);
            let (p, x, y, sc) = (b.get(Local(0)), b.get(Local(1)), b.konst(ty, 9), b.konst(Ty::U8, 4));
            let args = if op == CompareExchange { vec![p, x, y, sc, sc] } else { vec![p, x, sc] };
            let old = b.push(Inst::Atomic { op, ty, args });
            b.ret(old);
            let f = b.finish();
            let ssa = optimize(&f, &|_| None, Options::default()).func;
            for platform in [Platform::LinuxArm64, Platform::MacArm64] {
                for code in [pon_codegen::compile_fn_for(&f, platform), pon_emit::emit_for(&ssa, platform)] {
                    let image = Image::new(&[(f.sym, code)], false);
                    for x in [2u64, (-3i64) as u64] {
                        let a = (-3i64) as u64;
                        let new = match op {
                            CompareExchange => if x == a { 9 } else { a },
                            Swap => x, Add => a.wrapping_add(x), Sub => a.wrapping_sub(x),
                            And => a & x, Nand => !(a & x), Or => a | x, Xor => a ^ x,
                            Min | Max => if ty.is_signed() == (op == Min) { a } else { x },
                            _ => unreachable!(),
                        };
                        let mask = mask(ty);
                        let mut cell = (0xabab_abab_abab_abab & !mask) | (a & mask);
                        let arg = if ty.is_signed() { x } else { x & mask };
                        let (result, _) = image.run(f.sym, &[(&raw mut cell) as u64, arg]);
                        let Ran::Value(v) = result else { panic!("{result:?}") };
                        assert_eq!(v & mask, a & mask, "{op:?} {ty:?} {platform:?}");
                        assert_eq!(cell, (0xabab_abab_abab_abab & !mask) | (new & mask), "{op:?} {ty:?} {platform:?}");
                    }
                }
            }
        }
    }
}
