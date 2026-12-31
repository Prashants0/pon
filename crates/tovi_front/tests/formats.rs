//! What is printed: characters against the Rust that builds this test, and
//! formats against rustc.
mod common;
use common::*;
use tovi_ssa::ir::Interp;

const ABOUT: &str = r#"
fn main() {}
fn char(c: char) {
    print!("{c:?} {} {} {} {} ", c.is_alphabetic(), c.is_numeric(), c.is_alphanumeric(), c.is_whitespace());
    let s = c.to_string();
    println!("{s:?} {s} {} {c:>3}|{s:_<4}|{} {}", c.len_utf8(), c as u32, c.to_ascii_uppercase());
}
fn byte(b: u8) {
    let c = b as char;
    print!("{} {} {} {} ", b.is_ascii(), b.is_ascii_digit(), b.is_ascii_uppercase(), b.is_ascii_lowercase());
    print!("{} {} {} {} ", b.is_ascii_alphabetic(), b.is_ascii_alphanumeric(), b.is_ascii_hexdigit(), b.is_ascii_whitespace());
    print!("{} {} {} ", b.is_ascii_punctuation(), b.is_ascii_graphic(), b.is_ascii_control());
    print!("{} {} {} {} ", c.is_ascii(), c.is_ascii_digit(), c.is_ascii_uppercase(), c.is_ascii_lowercase());
    print!("{} {} {} {} ", c.is_ascii_alphabetic(), c.is_ascii_alphanumeric(), c.is_ascii_hexdigit(), c.is_ascii_whitespace());
    print!("{} {} {} ", c.is_ascii_punctuation(), c.is_ascii_graphic(), c.is_ascii_control());
    println!("{} {} {}", b.to_ascii_uppercase(), b.to_ascii_lowercase(), c.to_ascii_lowercase());
}
"#;

fn char(c: char) -> String {
    let (s, up) = (c.to_string(), c.to_ascii_uppercase());
    let of = (c.is_alphabetic(), c.is_numeric(), c.is_alphanumeric(), c.is_whitespace());
    format!("{c:?} {} {} {} {} {s:?} {s} {} {c:>3}|{s:_<4}|{} {up}\n", of.0, of.1, of.2, of.3, c.len_utf8(), c as u32)
}
fn byte(b: u8) -> String {
    let c = b as char;
    let of = [
        b.is_ascii(), b.is_ascii_digit(), b.is_ascii_uppercase(), b.is_ascii_lowercase(), b.is_ascii_alphabetic(), b.is_ascii_alphanumeric(), b.is_ascii_hexdigit(), b.is_ascii_whitespace(),
        b.is_ascii_punctuation(), b.is_ascii_graphic(), b.is_ascii_control(), c.is_ascii(), c.is_ascii_digit(), c.is_ascii_uppercase(), c.is_ascii_lowercase(), c.is_ascii_alphabetic(),
        c.is_ascii_alphanumeric(), c.is_ascii_hexdigit(), c.is_ascii_whitespace(), c.is_ascii_punctuation(), c.is_ascii_graphic(), c.is_ascii_control(),
    ];
    format!("{}{} {} {}\n", of.iter().map(|b| format!("{b} ")).collect::<String>(), b.to_ascii_uppercase(), b.to_ascii_lowercase(), c.to_ascii_lowercase())
}

#[test]
fn characters() {
    let p = compile(ABOUT).unwrap_or_else(|d| panic!("{d:#?}"));
    let ours = |f: &str, arg: u64| {
        let mut m = Interp::new(&p.fns, true, 1_000_000);
        assert!(m.call(p.sigs.lookup(f).unwrap().0, &[arg]).is_ok(), "{f} {arg:#x}");
        assert_eq!(m.state.mem.leaks(), 0);
        m.state.stdout
    };
    for b in 0..=255 { assert_eq!(ours("byte", b as u64), byte(b), "{b}") }
    // Every place where something about characters changes, and some between those.
    // `TOVI_ALL_CASES=1` asks for all of them.
    let all = std::env::var("TOVI_ALL_CASES").is_ok();
    let kind = |c: char| (c.is_alphabetic(), c.is_numeric(), c.is_whitespace(), c.escape_debug().count() > 1, c.len_utf8());
    let mut last = kind('\0');
    for c in '\0'..=char::MAX {
        let edge = kind(c) != last;
        last = kind(c);
        let before = char::from_u32((c as u32).wrapping_sub(1)).unwrap_or(c);
        for c in if edge { vec![before, c] } else if all || (c as u32).is_multiple_of(1009) { vec![c] } else { vec![] } { assert_eq!(ours("char", c as u64), char(c), "{c:?}") }
    }
}

/// Integers of every length, after other text.
#[test]
fn integers() {
    let p = compile("fn main() {}\nfn of(a: i64, b: u64) { let mut s = a.to_string(); s.push_str(&b.to_string()); println!(\"{a} {b}{s}\"); }").unwrap_or_else(|d| panic!("{d:#?}"));
    let mut seed = 3u64;
    let powers = (0..20).map(|k| 10u64.pow(k)).chain((0..64).map(|k| 1 << k)).flat_map(|n| [n - 1, n, n.wrapping_add(1)]);
    let random = (0..2000).map(|k| { seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407); seed >> (k % 64) });
    for n in powers.chain(random).chain([u64::MAX]) {
        for n in [n, n.wrapping_neg()] {
            let mut m = Interp::new(&p.fns, true, 100_000);
            assert!(m.call(p.sigs.lookup("of").unwrap().0, &[n, n]).is_ok(), "{n}");
            assert_eq!(m.state.stdout, format!("{a} {n}{a}{n}\n", a = n as i64));
        }
    }
}

/// Types that say themselves how they are written, and others with those in them.
const TYPES: &str = r#"use std::fmt::{self, Display};
#[derive(Debug, Clone)] struct P { x: i32, y: f64 }
#[derive(Debug, Clone)] struct T<A>(A, Option<A>);
#[derive(Debug, Clone)] enum E { A, B(String, char), C { p: P, all: Vec<Own> }, D(()) }
#[derive(Clone)] struct Own(i32);
impl fmt::Debug for Own { fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result { write!(f, "own\n<")?; fmt::Debug::fmt(&self.0, f)?; f.write_str(">") } }
impl Display for Own { fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result { if f.alternate() { f.pad("Own") } else { self.0.fmt(f) } } }
struct Pair<A, B>(A, B);
impl<A: Display, B: Display> Display for Pair<A, B> { fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result { self.0.fmt(f)?; write!(f, "/{:>4}/", self.1)?; self.1.fmt(f) } }
struct Said(&'static str);
impl fmt::Display for Said { fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result { f.pad(self.0) } }
impl fmt::Debug for Said { fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result { f.debug_struct("Said").field("text", &self.0).field("len", &Some(self.0.len())).finish() } }
struct Number(i64);
impl Display for Number { fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result { f.pad_integral(self.0 >= 0, "0n", &self.0.abs().to_string()) } }
struct List(Vec<Said>);
impl fmt::Debug for List { fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result { f.debug_list().entries(self.0.iter()).entry(&1.5).finish()?; f.debug_tuple("").field(&(1, 'x')).finish()?; f.debug_map().entry(&"k", &self.0.len()).key(&2).value(&[0u8; 0]).finish()?; f.debug_set().entries([1, 2]).finish() } }
struct Told; impl fmt::Display for Told { fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result { write!(f, "{:?} {:?} {:?} {} {}", f.width(), f.precision(), f.fill(), f.sign_plus(), f.sign_aware_zero_pad()) } }
fn main() {
"#;

/// Every flag with every type and value, in random combinations.
#[test]
fn formats() {
    if !have_rustc() { return }
    let mut seed = 7u64;
    let mut below = |n: usize| {
        seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (seed >> 33) as usize % n
    };
    let mut pick = |from: &[&'static str]| from[below(from.len())];
    let ints = ["0i32", "-7i64", "i64::MIN", "255u8", "-128i8", "u64::MAX", "77usize", "-1i16", "i32::MIN", "7u16"];
    let floats = ["0.0", "-0.0", "1.5", "0.05", "2.5", "-1.5", "1e-7", "1e21", "123456.789", "f64::NAN", "f64::INFINITY", "f64::NEG_INFINITY", "5e-324", "0.1 + 0.2", "f64::MAX", "1e16", "1e15", "9.995",
        "0.0f32", "-0.0f32", "1.5f32", "0.1f32", "1e-5f32", "1e16f32", "f32::MAX", "f32::MIN_POSITIVE", "f32::NAN", "f32::INFINITY", "f32::NEG_INFINITY", "1.4e-45f32"];
    let texts = ["\"\"", "\"ab\"", "\"a long piece of text\"", "\"tab\\t\\\"q\\\" ' é€😀\"", "String::from(\"né\")", "'a'", "'€'", "'\\''", "true", "false"];
    let lists = ["vec![1, -2]", "[0.5, 2.25]", "vec![\"a\", \"\\n\"]", "[['x'; 2]; 2]", "vec![vec![1u8]; 2]", "[true; 0]"];
    let shown = ["Own(5)", "Own(-12)", "Pair(1, -2)", "Pair(\"ab\", Pair(2.5, 'c'))", "Said(\"é words\")", "Number(-70)", "Number(8)", "Told", "&&Own(3)", "Pair(Own(1), String::from(\"s\"))"];
    let debugged = ["P { x: -1, y: 2.0 }", "T(1, None)", "T(\"q\", Some(\"r\"))", "T(P { x: 3, y: 0.125 }, None)", "E::A", "E::B(\"a\\nb\".to_string(), '\\'')", "E::C { p: P { x: 7, y: 1e20 }, all: vec![Own(1), Own(2)] }", "E::C { p: P { x: 7, y: 1e20 }, all: vec![] }",
        "E::D(())", "Own(4)", "[Some(Own(1)), None]", "(Own(1), T(Own(2), Some(Own(3))))", "Said(\"x\")", "List(vec![Said(\"a\"), Said(\"\")])", "List(vec![])", "\"12\".parse::<u8>()", "\"1x\".parse::<i32>()", "(\"\".parse::<f64>(), \"z\".parse::<bool>())", "Ok::<(), Own>(())", "&[&Own(1)]"];
    let mut programs = vec![];
    for _ in 0..16 {
        let mut body = String::new();
        for _ in 0..250 {
            let (value, kind) = match pick(&["int", "int", "float", "text", "list", "shown", "debugged"]) {
                "int" => (pick(&ints), pick(&["", "", "?", "x", "X", "o", "b", "e", "E"])),
                "float" => (pick(&floats), pick(&["", "?", "e", "E"])),
                "text" => (pick(&texts), pick(&["", "?"])),
                "shown" => (pick(&shown), ""),
                "debugged" => (pick(&debugged), "?"),
                _ => (pick(&lists), "?"),
            };
            let align = pick(&["", "", "<", "^", ">", "*<", "é^", "0>", "+>", "<<"]);
            let more = [pick(&["", "", "+"]), pick(&["", "", "#"]), pick(&["", "", "0"]), pick(&["", "1", "5", "12", "20", "w$", "wide$", "1$"]), pick(&["", "", ".0", ".1", ".3", ".10", ".w$", ".1$"])];
            let last = if more.iter().any(|m| m.contains("1$")) { pick(&[", 9", ", 2", ", w * 2"]) } else { "" };
            let named = if more[3] == "wide$" { ", wide = 11" } else { "" };
            body += &format!("println!(\"[{{:{align}{}{kind}}}]\", {value}{last}{named});\n", more.concat());
        }
        programs.push(format!("{TYPES}let w = 6;\n{body}}}\n"));
    }
    let ours: Vec<String> = programs.iter().map(|p| run(&compile(p).unwrap_or_else(|d| panic!("{:#?} {:?}", d[0], &p[d[0].start as usize..d[0].end as usize])), "main", 50_000_000).0).collect();
    for ((p, a), b) in programs.iter().zip(&ours).zip(rustc_run_all(&programs, &temp_dir("formats"))) {
        // Each piece of the output begins a line with `[`.
        let pieces = |s: &str| -> Vec<String> { s.split("\n[").map(String::from).collect() };
        if *a != b.0 { for (a, b) in pieces(a).iter().zip(pieces(&b.0)) { assert_eq!(*a, b) } }
        assert_eq!(*a, b.0, "{p}");
    }
}

#[test]
fn scientific() {
    if !have_rustc() { return }
    let prog = r#"fn main() {
    let floats = [
        0.0f64, -0.0, 1.0, -1.0, 0.1, 0.3, 0.1 + 0.2, 0.5, 1.5, 2.5, 1.25, 1.35, 0.05, 0.15, 0.25, 0.35,
        9.999, 9.995, 9.95, 9.999999999999998, 99.99999999999999, 3.1415926535, -0.00012345, 1234567.89,
        1e-9, 1e-5, 1e-4, 1e15, 1e16, 1e21, 1e22, 1e23, 5e-324, -5e-324, f64::MIN_POSITIVE, f64::MAX,
        -f64::MAX, f64::INFINITY, f64::NEG_INFINITY, f64::NAN,
    ];
    for f in floats {
        println!("{f:e}|{f:E}|{f:.0e}|{f:.1e}|{f:.2e}|{f:.3E}|{f:+.3e}|{f:010.2E}|{f:>12.2e}|{f:<12.2e}|{f:*^12.1E}");
    }
    for p in [0usize, 1, 2, 5, 17, 25] {
        for f in [0.0f64, -0.0, 9.9999, 5e-324, 1.7976931348623157e308, 123.456789] {
            println!("{f:.*e}|{f:>10.*E}", p, p);
        }
    }
    let ints = [0i64, 1, -1, 5, 10, 15, 25, 35, 42, -42, 95, 99, 100, 105, 115, 125, 135, 150, 250, 995, 999, -999, 123456, 1000000, i64::MIN, i64::MAX];
    for n in ints {
        println!("{n:e}|{n:E}|{n:.0e}|{n:.1e}|{n:.2e}|{n:+.2E}|{n:010e}|{n:>12.3e}");
    }
    let uints = [0u64, 1, 10, 42, 99, 100, 999, 123456, u64::MAX];
    for u in uints {
        println!("{u:e}|{u:E}|{u:.0e}|{u:.2e}|{u:010E}");
    }
    let small: i8 = -128;
    let byte: u8 = 255;
    println!("{small:e}|{small:.1E}|{byte:e}|{byte:.0e}");
}
"#;
    let ours = run(&compile(prog).unwrap_or_else(|d| panic!("{d:#?}")), "main", 50_000_000).0;
    let theirs = &rustc_run_all(&[prog.to_string()], &temp_dir("scientific"))[0].0;
    if ours != *theirs {
        for (i, (a, b)) in ours.lines().zip(theirs.lines()).enumerate() {
            assert_eq!(a, b, "line {i}");
        }
    }
    assert_eq!(ours, *theirs);
}

#[test]
fn f32_all() {
    if !have_rustc() { return }
    let prog = r#"use std::f32::consts;
#[derive(Debug, Clone, Copy, PartialEq)]
struct Vec3 { x: f32, y: f32, z: f32 }
const C1: f32 = 1.5;
const C2: f32 = -2.25f32;
const TABLE: [f32; 4] = [0.0, 1.5, -3.25, f32::MAX];
fn sum8(a: f32, b: f32, c: f32, d: f32, e: f32, f: f32, g: f32, h: f32) -> f32 {
    a + b + c + d + e + f + g + h
}
fn main() {
    // Exact single-precision literal rounding (no double rounding!)
    let exact: f32 = 16777217.0000000000000001;
    let half: f32 = 16777217.0;
    println!("lit: {:x} {:x} {} {} {:?}", exact.to_bits(), half.to_bits(), C1, C2, TABLE);
    // Constants
    println!("consts: {} {} {} {} {} {} {}", f32::MAX, f32::MIN, f32::MIN_POSITIVE, f32::EPSILON, f32::INFINITY, f32::NEG_INFINITY, f32::NAN);
    println!("math_c: {} {} {} {} {}", consts::PI, consts::TAU, consts::E, consts::SQRT_2, consts::LN_2);
    // Arithmetic, unary, comparisons, rem, methods
    let vals: [f32; 16] = [
        0.0, -0.0, 1.0, -1.0, 0.1, 0.3, 1.5, -2.5, 1e-5, 1e-4, 1e15, 1e16, 1.4e-45,
        f32::MIN_POSITIVE, f32::MAX, f32::NAN,
    ];
    for x in vals {
        println!("{x}|{x:?}|{x:.0}|{x:.2}|{x:e}|{x:E}|{x:.2e}|{x:+.2E}|{x:010}|{}", x.to_string());
        println!("cls: {} {} {} {} {} {} {} {:x} {:?}", x.is_nan(), x.is_infinite(), x.is_finite(), x.is_normal(), x.is_subnormal(), x.is_sign_negative(), x.is_sign_positive(), x.to_bits(), x.to_le_bytes());
        println!("ops: {} {} {} {} {} {} {} {} {} {}", x.abs(), x.sqrt(), x.floor(), x.ceil(), x.trunc(), x.round(), x.round_ties_even(), x.fract(), x.recip(), x.signum());
    }
    // Casts (including saturating, NaN, inf, f32 <-> f64)
    for x in [0.0f32, -0.0, 42.9, -42.9, 1e20, -1e20, f32::INFINITY, f32::NEG_INFINITY, f32::NAN] {
        println!("cast: {} {} {} {} {} {} {} {} {}", x as i8, x as u8, x as i32, x as u32, x as i64, x as u64, x as isize, x as usize, x as f64);
    }
    for n in [i64::MIN, -1, 0, 1, 16777216, 16777217, 16777218, i64::MAX] {
        println!("i2f: {:x} {:x}", (n as f32).to_bits(), (n as u64 as f32).to_bits());
    }
    // From / Into, Sum / Product, parse, Debug in structs/Vec/arrays, >8 args
    let a: f32 = 42u8.into();
    let b: f32 = (-7i16).into();
    let c: f32 = true.into();
    let d: f64 = a.into();
    println!("from: {a} {b} {c} {d}");
    let v: Vec<f32> = vec![1.25, 2.5, 3.75, 4.0];
    let s1: f32 = v.iter().sum();
    let p1: f32 = v.iter().product();
    let s2: f32 = v.iter().copied().sum();
    let p2: f32 = v.iter().copied().product();
    println!("iter: {s1} {p1} {s2} {p2} {v:?}");
    let p = Vec3 { x: 1.0, y: 0.1, z: -0.0 };
    println!("struct: {p:?} {p:#?} {}", sum8(1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0));
    for s in ["0.0", "-0.0", "0.1", "3.1415927", "1e-45", "1e40", "-inf", "NaN", "", "abc"] {
        println!("parse {s:?}: {:?}", s.parse::<f32>());
    }
    // Batched random bit patterns (500 values)
    let mut seed: u32 = 0x12345678;
    for _ in 0..500 {
        seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
        let f = f32::from_bits(seed);
        println!("{f}|{f:?}|{f:e}|{f:.2}");
    }
    // Match on f32
    for x in [-0.0f32, 0.0, 1.5, 2.5, f32::NAN] {
        let tag = match x { 0.0 => "z", 1.0..=2.0 => "mid", _ => "other" };
        println!("m: {tag}");
    }
    // f32::min / max / clamp / total_cmp / copysign / powi / rem_euclid / div_euclid
    println!("cmp: {:?} {:?} {} {} {} {} {} {} {}",
        (-0.0f32).total_cmp(&0.0), f32::NAN.total_cmp(&f32::INFINITY),
        (-1.0f32).min(0.0).to_bits(), (1.0f32).max(f32::NAN), (5.0f32).clamp(0.0, 3.0),
        (2.0f32).copysign(-1.0), (2.0f32).powi(-3), (-1.5f32).rem_euclid(1.0), (-1.5f32).div_euclid(1.0));
}
"#;
    let ours = run(&compile(prog).unwrap_or_else(|d| panic!("{d:#?}")), "main", 50_000_000).0;
    let theirs = &rustc_run_all(&[prog.to_string()], &temp_dir("f32_all"))[0].0;
    if ours != *theirs {
        for (i, (a, b)) in ours.lines().zip(theirs.lines()).enumerate() {
            assert_eq!(a, b, "line {i}");
        }
    }
    assert_eq!(ours, *theirs);
    // Rust leaves the sign of zero open for min/max of -0.0 and +0.0; Tovi always orders -0.0 < +0.0.
    let zero_order = "fn main() { println!(\"{:x} {:x}\", (-0.0f32).min(0.0).to_bits(), 0.0f32.max(-0.0).to_bits()); }";
    assert_eq!(run(&compile(zero_order).unwrap(), "main", 1_000_000).0, "80000000 0\n");
}

#[test]
fn format_arg_range() {
    // Width or precision > 65535 at runtime must panic with "Formatting argument out of range" for every hole kind.
    let cases = [
        ("str_w", "let n = 65536usize; let _ = format!(\"{:n$}\", \"a\");"),
        ("str_p", "let n = 65536usize; let _ = format!(\"{:.n$}\", \"abc\");"),
        ("char_w", "let n = 65536usize; let _ = format!(\"{:n$}\", 'a');"),
        ("char_p", "let n = 65536usize; let _ = format!(\"{:.n$}\", 'a');"),
        ("bool_w", "let n = 65536usize; let _ = format!(\"{:n$}\", true);"),
        ("bool_p", "let n = 65536usize; let _ = format!(\"{:.n$}\", false);"),
        ("int_w", "let n = 65536usize; let _ = format!(\"{:n$}\", 42i32);"),
        ("int_x", "let n = 65536usize; let _ = format!(\"{:n$x}\", 42u64);"),
        ("int_e", "let n = 65536usize; let _ = format!(\"{:.n$e}\", 42i64);"),
        ("f64_w", "let n = 65536usize; let _ = format!(\"{:n$}\", 1.5f64);"),
        ("f64_p", "let n = 65536usize; let _ = format!(\"{:.n$}\", 1.5f64);"),
        ("f64_e", "let n = 65536usize; let _ = format!(\"{:.n$e}\", 1.5f64);"),
        ("f32_p", "let n = 65536usize; let _ = format!(\"{:.n$}\", 1.5f32);"),
        ("f32_e", "let n = 65536usize; let _ = format!(\"{:.n$e}\", 1.5f32);"),
        ("dbg_w", "let n = 65536usize; let _ = format!(\"{:n$?}\", vec![1, 2]);"),
        ("dbg_p", "let n = 65536usize; let _ = format!(\"{:.n$?}\", 1.5f64);"),
        ("u128_w", "let n = 65536usize; let _ = format!(\"{:n$}\", 1u128 << 100);"),
        ("i128_e", "let n = 65536usize; let _ = format!(\"{:.n$e}\", -1i128 << 100);"),
    ];
    for (name, body) in cases {
        let src = format!("fn main() {{ {body} }}");
        let p = compile(&src).unwrap_or_else(|d| panic!("{name}: {d:#?}"));
        let mut m = Interp::new(&p.fns, true, 5_000_000);
        let err = m.call(p.sigs.lookup("main").unwrap().0, &[]).expect_err(name);
        assert!(format!("{err:?}").contains("Formatting argument out of range"), "{name}: {err:?}");
    }
    // 65535 itself is allowed.
    let ok = compile("fn main() { let n = 65535usize; let s = format!(\"{:.n$}\", \"hi\"); println!(\"{s}\"); }").unwrap();
    assert_eq!(run(&ok, "main", 5_000_000).0, "hi\n");
}

#[test]
fn i128_u128_all() {
    let prog = r#"
use std::collections::{BTreeMap, HashMap};
use std::hash::{DefaultHasher, Hash, Hasher};
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
struct Wide { u: u128, i: i128 }
const C_U: u128 = (1u128 << 127) + 12345678901234567890123456789;
const C_I: i128 = -(1i128 << 100) - 987654321;
fn sum5(a: u128, b: u128, c: u128, d: u128, e: u128) -> u128 { a.wrapping_add(b).wrapping_add(c).wrapping_add(d).wrapping_add(e) }
fn h<T: Hash>(x: &T) -> u64 { let mut s = DefaultHasher::new(); x.hash(&mut s); s.finish() }
fn main() {
    println!("C: {C_U} {C_I} {}", sum5(1, 2, 3, 1u128 << 70, 1u128 << 120));
    for v in [0u128, 1, u64::MAX as u128, 1u128 << 64, 10u128.pow(38), u128::MAX] {
        println!("U: {v} {:x} {:#X} {:o} {:e} {:.2E} {:+041} {}", v, v, v, v, v, v, format!("{v}").parse::<u128>().unwrap());
    }
    for v in [0i128, -1, i64::MIN as i128, -(1i128 << 64), i128::MIN, i128::MAX] {
        println!("I: {v} {:x} {:e} {:.2E} {:+041} {}", v, v, v, v, format!("{v}").parse::<i128>().unwrap());
    }
    for s in ["", "x", "-1", "340282366920938463463374607431768211456", "-170141183460469231731687303715884105729"] {
        println!("P: {:?} {:?}", s.parse::<u128>(), s.parse::<i128>());
    }
    println!("R: {:?} {:?}", u128::from_str_radix("ffffffffffffffffffffffffffffffff", 16), i128::from_str_radix("-80000000000000000000000000000000", 16));
    let mut vu = vec![u128::MAX, 0, 1u128 << 64, 5, 1u128 << 127];
    vu.sort();
    let mut vi = vec![i128::MAX, i128::MIN, 0, -1, 1];
    vi.sort();
    println!("S: {vu:?} {vi:?} {:?}", vu.binary_search(&(1u128 << 64)));
    let mut hm: HashMap<u128, i128> = HashMap::new();
    let mut bm: BTreeMap<i128, u128> = BTreeMap::new();
    hm.insert(C_U, C_I);
    bm.insert(C_I, C_U);
    println!("M: {:?} {:?} {} {:?}", hm.get(&C_U), bm.get(&C_I), h(&C_U) ^ h(&C_I), Wide { u: C_U, i: C_I });
    for x in [0u128, 1u128 << 53, 0xffffff7f_ffffffff_ffffffff_ffffffffu128, u128::MAX] {
        println!("F: {:x} {:x} {} {}", (x as f64).to_bits(), (x as f32).to_bits(), x.isqrt(), x.leading_zeros());
    }
    for x in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY, -1.5, 1e30, 1e40] {
        println!("G: {} {}", x as u128, x as i128);
    }
    let mut s = 0u128;
    for x in (u128::MAX - 2)..=u128::MAX { s = s.wrapping_add(x); }
    for (i, x) in (0i128..10).rev().step_by(3).enumerate() { s = s.wrapping_add((i as u128) ^ (x as u128)); }
    println!("L: {s} {} {}", u128::from(9u64), u64::try_from(C_U).is_err());
}
"#;
    let ours = run(&compile(prog).unwrap_or_else(|d| panic!("{d:#?}")), "main", 50_000_000).0;
    let theirs = &rustc_run_all(&[prog.to_string()], &temp_dir("i128_u128_all"))[0].0;
    assert_eq!(ours, *theirs);
}

#[test]
fn small_numeric_methods() {
    let prog = r#"
fn main() {
    // Exhaustive i8 midpoint (all 65536 pairs folded into a hash)
    let mut h: u64 = 0;
    for a in i8::MIN..=i8::MAX {
        for b in i8::MIN..=i8::MAX {
            let m = a.midpoint(b);
            h = h.wrapping_mul(1315423911).wrapping_add(m as u8 as u64);
        }
    }
    println!("i8_mid: {h}");

    // Signed midpoint, overflowing_abs, checked_isqrt, overflowing_{shl,shr,div,rem,div_euclid,rem_euclid,pow}
    for (a, b) in [(i64::MIN, -1i64), (i64::MIN, 2), (i64::MAX, i64::MIN), (-7, 3), (-7, -3), (7, -3), (0, 5)] {
        println!("i64: {:?} {:?} {:?} {:?} {:?} {:?} {:?} {:?} {:?} {:?}",
            a.midpoint(b), a.overflowing_abs(), a.checked_isqrt(),
            a.overflowing_div(b), a.overflowing_rem(b), a.overflowing_div_euclid(b), a.overflowing_rem_euclid(b),
            a.overflowing_shl(63), a.overflowing_shl(64), a.overflowing_shr(65));
    }
    for (a, b) in [(i128::MIN, -1i128), (i128::MIN, i128::MAX), (-9, 4), (100, -7)] {
        println!("i128: {:?} {:?} {:?} {:?} {:?} {:?} {:?} {:?} {:?} {:?}",
            a.midpoint(b), a.overflowing_abs(), a.checked_isqrt(),
            a.overflowing_div(b), a.overflowing_rem(b), a.overflowing_div_euclid(b), a.overflowing_rem_euclid(b),
            a.overflowing_shl(127), a.overflowing_shl(128), a.overflowing_pow(3));
    }
    for (a, e) in [(2i32, 30u32), (2, 31), (-2, 31), (-2, 32), (3, 20)] {
        println!("pow: {:?}", a.overflowing_pow(e));
    }

    // Unsigned carrying_add, borrowing_sub, carrying_mul, carrying_mul_add across all widths
    for c in [false, true] {
        println!("u8cb: {:?} {:?} {:?}", u8::MAX.carrying_add(0, c), u8::MAX.carrying_add(u8::MAX, c), 0u8.borrowing_sub(0, c));
        println!("u64cb: {:?} {:?} {:?}", u64::MAX.carrying_add(0, c), u64::MAX.carrying_add(u64::MAX, c), 0u64.borrowing_sub(1, c));
        println!("u128cb: {:?} {:?} {:?}", u128::MAX.carrying_add(0, c), u128::MAX.carrying_add(u128::MAX, c), 0u128.borrowing_sub(1, c));
    }
    println!("cm8: {:?} {:?}", u8::MAX.carrying_mul(u8::MAX, u8::MAX), u8::MAX.carrying_mul_add(u8::MAX, u8::MAX, u8::MAX));
    println!("cm16: {:?} {:?}", u16::MAX.carrying_mul(u16::MAX, u16::MAX), u16::MAX.carrying_mul_add(u16::MAX, u16::MAX, u16::MAX));
    println!("cm32: {:?} {:?}", u32::MAX.carrying_mul(u32::MAX, u32::MAX), u32::MAX.carrying_mul_add(u32::MAX, u32::MAX, u32::MAX));
    println!("cm64: {:?} {:?}", u64::MAX.carrying_mul(u64::MAX, u64::MAX), u64::MAX.carrying_mul_add(u64::MAX, u64::MAX, u64::MAX));
    println!("cmus: {:?} {:?}", usize::MAX.carrying_mul(usize::MAX, usize::MAX), usize::MAX.carrying_mul_add(usize::MAX, usize::MAX, usize::MAX));
    println!("cm128: {:?} {:?}", u128::MAX.carrying_mul(u128::MAX, u128::MAX), u128::MAX.carrying_mul_add(u128::MAX, u128::MAX, u128::MAX));
    let mut rng = 0xfeed_face_cafe_babeu64;
    let mut cu128 = 0u128;
    for _ in 0..200 {
        rng = rng.wrapping_mul(6364136223846793005).wrapping_add(1);
        let a = (rng as u128) | ((rng.rotate_left(17) as u128) << 64);
        rng = rng.wrapping_mul(6364136223846793005).wrapping_add(1);
        let b = (rng as u128) | ((rng.rotate_left(29) as u128) << 64);
        rng = rng.wrapping_mul(6364136223846793005).wrapping_add(1);
        let k = (rng as u128) | ((rng.rotate_left(41) as u128) << 64);
        let (lo, hi) = a.carrying_mul_add(b, k, a ^ b);
        cu128 = cu128.wrapping_add(lo ^ hi);
    }
    println!("cm128_rand: {cu128}");

    // Float midpoint & to/from_{le,be,ne}_bytes
    let fs64 = [0.0f64, -0.0, 1.0, -1.0, f64::MIN_POSITIVE, 5e-324, f64::MAX, f64::MIN, f64::INFINITY, f64::NEG_INFINITY, f64::NAN];
    for a in fs64 {
        assert_eq!(f64::from_le_bytes(a.to_le_bytes()).to_bits(), a.to_bits());
        assert_eq!(f64::from_be_bytes(a.to_be_bytes()).to_bits(), a.to_bits());
        assert_eq!(f64::from_ne_bytes(a.to_ne_bytes()).to_bits(), a.to_bits());
        for b in fs64 {
            let m = a.midpoint(b);
            if m.is_nan() { print!("N"); } else { print!("{:x}", m.to_bits()); }
        }
        println!();
    }
    let fs32 = [0.0f32, -0.0, 1.0, -1.0, f32::MIN_POSITIVE, 1.4e-45, f32::MAX, f32::MIN, f32::INFINITY, f32::NEG_INFINITY, f32::NAN];
    for a in fs32 {
        assert_eq!(f32::from_le_bytes(a.to_le_bytes()).to_bits(), a.to_bits());
        assert_eq!(f32::from_be_bytes(a.to_be_bytes()).to_bits(), a.to_bits());
        assert_eq!(f32::from_ne_bytes(a.to_ne_bytes()).to_bits(), a.to_bits());
        for b in fs32 {
            let m = a.midpoint(b);
            if m.is_nan() { print!("N"); } else { print!("{:x}", m.to_bits()); }
        }
        println!();
    }
}
"#;
    let ours = run(&compile(prog).unwrap_or_else(|d| panic!("{d:#?}")), "main", 50_000_000).0;
    let theirs = &rustc_run_all(&[prog.to_string()], &temp_dir("small_numeric_methods"))[0].0;
    assert_eq!(ours, *theirs);
}
