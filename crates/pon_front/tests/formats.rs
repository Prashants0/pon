//! What is printed: characters against the Rust that builds this test, and
//! formats against rustc.
mod common;
use common::*;
use pon_ssa::ir::Interp;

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
    // `PON_ALL_CASES=1` asks for all of them.
    let all = std::env::var("PON_ALL_CASES").is_ok();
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
    let floats = ["0.0", "-0.0", "1.5", "0.05", "2.5", "-1.5", "1e-7", "1e21", "123456.789", "f64::NAN", "f64::INFINITY", "f64::NEG_INFINITY", "5e-324", "0.1 + 0.2", "f64::MAX", "1e16", "1e15", "9.995"];
    let texts = ["\"\"", "\"ab\"", "\"a long piece of text\"", "\"tab\\t\\\"q\\\" ' é€😀\"", "String::from(\"né\")", "'a'", "'€'", "'\\''", "true", "false"];
    let lists = ["vec![1, -2]", "[0.5, 2.25]", "vec![\"a\", \"\\n\"]", "[['x'; 2]; 2]", "vec![vec![1u8]; 2]", "[true; 0]"];
    let mut programs = vec![];
    for _ in 0..12 {
        let mut body = String::new();
        for _ in 0..250 {
            let (value, kind) = match pick(&["int", "int", "float", "text", "list"]) {
                "int" => (pick(&ints), pick(&["", "", "?", "x", "X", "o", "b"])),
                "float" => (pick(&floats), pick(&["", "?"])),
                "text" => (pick(&texts), pick(&["", "?"])),
                _ => (pick(&lists), "?"),
            };
            let align = pick(&["", "", "<", "^", ">", "*<", "é^", "0>", "+>", "<<"]);
            let more = [pick(&["", "", "+"]), if kind == "?" { "" } else { pick(&["", "", "#"]) }, pick(&["", "", "0"]), pick(&["", "1", "5", "12", "20"]), pick(&["", "", ".0", ".1", ".3", ".10"])];
            body += &format!("println!(\"[{{:{align}{}{kind}}}]\", {value});\n", more.concat());
        }
        programs.push(format!("fn main() {{\n{body}}}\n"));
    }
    let ours: Vec<String> = programs.iter().map(|p| run(&compile(p).unwrap_or_else(|d| panic!("{:#?} {:?}", d[0], &p[d[0].start as usize..d[0].end as usize])), "main", 50_000_000).0).collect();
    for ((p, a), b) in programs.iter().zip(&ours).zip(rustc_run_all(&programs, &temp_dir("formats"))) {
        for ((line, a), b) in p.lines().skip(1).zip(a.lines()).zip(b.0.lines()) { assert_eq!(a, b, "{line}") }
        assert_eq!(*a, b.0);
    }
}
