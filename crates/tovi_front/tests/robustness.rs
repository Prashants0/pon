//! Nothing may panic, hang or overflow the stack, whatever the input.
mod common;
use common::*;
use std::time::{Duration, Instant};

fn programs() -> Vec<&'static str> {
    include_str!("programs.txt").split("//#").skip(1).map(|p| p.split_once('\n').unwrap().1).collect()
}

struct Rng(u64);
impl Rng {
    fn below(&mut self, n: usize) -> usize {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        ((self.0 >> 33) % n.max(1) as u64) as usize
    }
}

/// Prints the program if the compiler panics on it.
struct Culprit<'a>(&'a str);
impl Drop for Culprit<'_> {
    fn drop(&mut self) { if std::thread::panicking() { eprintln!("---- the program:\n{}", self.0.chars().take(5000).collect::<String>()) } }
}

/// `compile` also checks diagnostic ranges and the IR.
fn survive(src: &str) {
    let _culprit = Culprit(src);
    let _ = compile(src);
}

/// Lower the text as one function, without `scan` having vetted it.
fn survive_unscanned(src: &str) {
    let _culprit = Culprit(src);
    let item = tovi_front::Item {
        name: "f".into(), sig: tovi_front::Sig::Fn(tovi_front::FnSig::default()),
        start: 0, end: src.len() as u32, line: 1, col: 0, is_test: false, expects: Default::default(), testing: false, within: None, allows: 0,
    };
    let mut sigs = tovi_front::Sigs::new();
    assert!(tovi_front::lower_fn(src, &item, &sigs).is_err(), "the name is not interned");
    sigs.intern("f");
    if let Err(d) = tovi_front::lower_fn(src, &item, &sigs) { for d in &d { check_diag(src, d) } }
}

/// What something costs: the time that passes, or that of the processor if that is less, as on a busy computer.
struct Clock(Instant, Duration);
impl Clock {
    fn start() -> Clock { Clock(Instant::now(), Clock::processor()) }
    fn elapsed(&self) -> Duration { self.0.elapsed().min(Clock::processor() - self.1) }
    /// Of this whole process.
    fn processor() -> Duration {
        unsafe extern "C" { fn clock_gettime(clock: i32, time: *mut [i64; 2]) -> i32; }
        const PROCESS_CPUTIME: i32 = if cfg!(target_os = "macos") { 12 } else { 2 };
        let mut time = [0; 2];
        assert_eq!(unsafe { clock_gettime(PROCESS_CPUTIME, &mut time) }, 0);
        Duration::new(time[0] as u64, time[1] as u32)
    }
}

#[test]
fn truncated_programs() {
    let mut hunt = Hunt::default();
    for p in programs() {
        for i in (0..p.len()).filter(|&i| p.is_char_boundary(i)) {
            hunt.probe(&p[..i], |s| { let _ = compile(s); });
            hunt.probe(&p[i..], |s| { let _ = compile(s); });
            hunt.probe(&p[..i], survive_unscanned);
            // Closed again, so that `lower_fn` sees it too.
            hunt.probe(&format!("{}}}", &p[..i]), |s| { let _ = compile(s); });
        }
    }
    hunt.finish(&temp_dir("truncated_programs"));
}

#[test]
fn mutated_programs() {
    let mut hunt = Hunt::default();
    let words = [
        "{", "}", "(", ")", "[", "]", "<", ">", ";", ":", ",", ".", "..", "::", "=", "==", "<-", "->", "=>", "+", "-", "!", "&", "|",
        "&&", "||", "<<", ">>=", "as", "as u8", "if", "else", "while", "loop", "break", "continue", "return", "let", "mut", "fn", "x",
        "_", "1", "1u8", "0x", "1.5", "99999999999999999999", "2147483648", "\"", "\"{\"", "'", "'a", "'a'", "\\", "//", "///", "//!", "/*", "*/", "#",
        "#[test]", "println!", "println!(\"{}\")", "assert!", "assert_eq!(1,", "panic!()", "é", "\u{202E}", "\0", "\r", "\n", "r#\"", "b'", "struct",
        "i32", "bool", "()", "true", "?", "@", "$", "~", "`",
        "struct S { x: i32 }", "struct S", "impl S {", "impl", "const N: i32 = 1;", "const", "#[derive(Clone, Copy)]", "Self", "self", "&self", "&mut ", ".x", ".0", ".len()", ".clone()",
        "[1, 2]", "[0; 3]", "[i32; 2]", "&[i32]", "[0]", "for i in 0..3 {", "in", "..=", "f64", "1e9", "2.", "f64::MAX", "i32::MIN", "{:?}", "{:.2}", ".sqrt()", "S { x: 1 }", "S::new", "usize",
    ];
    let mut r = Rng(std::env::var("TOVI_FUZZ_SEED").ok().and_then(|s| s.parse().ok()).unwrap_or(1));
    let programs = programs();
    for _ in 0..40_000 {
        let mut s = programs[r.below(programs.len())].to_string();
        for _ in 0..1 + r.below(4) {
            let mut at = |s: &str| { let mut i = r.below(s.len() + 1); while !s.is_char_boundary(i) { i -= 1 } i };
            let (a, b) = (at(&s), at(&s));
            match r.below(4) {
                0 => s.insert_str(a, words[r.below(words.len())]),
                1 => s.insert_str(a, &format!(" {} ", words[r.below(words.len())])),
                2 => { let b = (a.min(b) + 12).min(a.max(b)); if s.is_char_boundary(b) { s.replace_range(a.min(b)..b, "") } }
                _ => { let t = s[a.min(b)..a.max(b)].to_string(); if t.len() < 60 { s.insert_str(a, &t) } }
            }
        }
        hunt.probe(&s, |s| { let _ = compile(s); });
        hunt.probe(&s, survive_unscanned);
    }
    hunt.finish(&temp_dir("mutated_programs"));
}

#[test]
fn random_words() {
    let mut hunt = Hunt::default();
    let words = [
        "{ ", "} ", "( ", ") ", "; ", "x ", "x ", "1 ", "+ ", "- ", "= ", "== ", "&& ", "if ", "else ", "while ", "loop ", "break ", "return ",
        "let ", "mut ", ": ", "i32 ", "bool ", ", ", "f(", "println!(", "\"{}\"", "\"{x}\"", ".wrapping_add(", "as ", "! ", "true ", "assert!(", "+= ",
        "for ", "in ", ".. ", "..= ", "[ ", "] ", "& ", "&mut ", ". ", "len() ", "clone() ", "1.5 ", "sqrt() ", "S ", "{ x: ", "f64 ", "const N: i32 = ", "fn g() ", "* ", ":: ", "MAX ",
    ];
    let mut r = Rng(std::env::var("TOVI_FUZZ_SEED").ok().and_then(|s| s.parse().ok()).unwrap_or(2));
    for _ in 0..60_000 {
        let n = r.below(30);
        let body: String = (0..n).map(|_| words[r.below(words.len())]).collect();
        hunt.probe(&format!("fn f(x: i32) {{ {body} }}"), survive_unscanned);
    }
    hunt.finish(&temp_dir("random_words"));
}

#[test]
fn deep_nesting() {
    // On half the default stack of a thread, in an unoptimised build.
    std::thread::Builder::new().stack_size(1 << 20).spawn(|| {
        let n = 100_000;
        let nested = [
            ("(", ")"), ("{", "}"), ("-", ""), ("!", ""), ("- -", ""), ("&", ""), ("*", ""), ("if true {", "}"), ("while true {", "}"), ("loop {", "}"),
            ("if ", " {}"), ("while ", " {}"), ("if true { 1 } else {", "}"), ("if true { 1 } else ", ""), ("if true { 1 } else if true ", ""), ("f(", ")"),
            ("f(1, ", ")"), ("1 + ", ""), ("1 * 1 + ", ""), ("1 + (", ")"), ("true && ", ""), ("true && (", ")"), ("x = ", ""), ("x += ", ""), ("return ", ""),
            ("break ", ""), ("println!(\"{}\", ", ")"), ("assert!(", ")"), ("assert_eq!(1, ", ")"), ("let x = {", "}"), ("x[", "]"), ("x.y(", ")"),
            ("1.wrapping_add(", ")"), ("x::", ""), ("[", "]"), ("/*", "*/"), ("|x| ", ""), ("'a: ", ""), ("return {", "}"), ("break {", "}"), ("(-", ")"),
            ("for i in 0..1 {", "}"), ("for i in ", " {}"), ("for i in 0..", " {}"), ("[1; ", "]"), ("[1, ", "]"), ("S { x: ", "}"), ("x[1 + ", "]"), ("f(&", ")"), ("f(&mut ", ")"),
            ("x[0]", ""), ("x.y", ".y"), ("x", "[0]"), ("x", ".clone()"), ("1 as ", ""), ("const N: i32 = ", ";"), ("let x: [", "; 1]"), ("let x: &", ""), ("1. + ", ""), ("*x = ", ""),
            ("return if true {", "}"), ("x == ", ""), ("1 < ", ""), ("1 << ", ""),
        ];
        for (open, close) in nested {
            for tail in ["1", "", "true"] {
                let (a, b) = (open.repeat(n), close.repeat(n));
                for body in [format!("{a}{tail}{b}"), format!("{a}{tail}"), format!("let y = {a}{tail}{b};"), format!("loop {{ {a}{tail}{b} }}")] {
                    let t = Clock::start();
                    survive(&format!("fn f(x: i32) {{ {body} }}"));
                    survive_unscanned(&format!("fn f(x: i32) {{ {body}"));
                    assert!(t.elapsed() < Duration::from_secs(20), "slow: {open}");
                }
            }
        }
    }).unwrap().join().unwrap();
}

#[test]
fn deepest_accepted_nesting_fits_the_stack() {
    std::thread::Builder::new().stack_size(1 << 20).spawn(|| {
        let mut accepted = 0;
        for (open, close) in [
            ("(", ")"), ("{", "}"), ("-", ""), ("if c {", "} else { 1 }"), ("if c { 1 } else {", "}"), ("loop { break ", "}"), ("f(c, ", ")"), ("1 + (", ")"),
            ("(1 + ", ")"), ("{ let y: i32 = ", "; y }"), ("if { x = 1; 1 == ", " } { 1 } else { 2 }"), ("f(c && c || 1 == ", ", 1)"),
            ("{ println!(\"{}\", ", "); 1 }"), ("{ assert_eq!(1, ", "); 1 }"), ("{ while c { ", "; } 1 }"), ("1i32.wrapping_add(", ")"),
            ("{ for i in 0..(", ") {} 1 }"), ("{ for i in 0..2 { ", "; } 1 }"), ("[1, ", "][0]"), ("[", "; 2][0]"), ("S { x: ", " }.x"), ("g(&", ")"),
        ] {
            let mut best = 0;
            for n in 0..260 {
                let src = format!("struct S {{ x: i32 }} fn g(x: &i32) -> i32 {{ *x }} fn f(c: bool, mut x: i32) -> i32 {{ {}1{} }}", open.repeat(n), close.repeat(n));
                if compile(&src).is_ok() { best = n }
            }
            assert!(best >= 25, "{open}: only {best} levels");
            accepted += 1;
        }
        assert_eq!(accepted, 22);
    }).unwrap().join().unwrap();
}

#[test]
fn long_flat_code() {
    let n = 20_000;
    for (open, middle, close) in [
        ("1", " + 1", ""), ("x", " * x - x", ""), ("if c { 1 }", " else if c { 2 }", " else { 3 }"), ("{ ", "x += 1; ", "x }"), ("{ ", "let y = x; ", "y }"),
        ("{ ", "if c { x -= 1 } ", "x }"), ("{ ", "println!(\"{x}\"); ", "x }"), ("{ ", "f(c, x); ", "x }"), ("{ ", "{ let z; z = x; } ", "x }"),
    ] {
        let src = format!("fn f(c: bool, mut x: i32) -> i32 {{ {open}{}{close} }}", middle.repeat(n));
        let t = Clock::start();
        if let Err(d) = compile(&src) { panic!("{middle}: {:?}", d[0]) }
        assert!(t.elapsed() < Duration::from_secs(30), "slow: {middle}: {:?}", t.elapsed());
    }
    // One error each, many times over.
    for middle in ["y; ", "x = true; ", "let a: f32 = 1; ", "-\"a\"; ", "g(); "] {
        let d = compile(&format!("fn f(c: bool, mut x: i32) {{ {} }}", middle.repeat(n))).err().unwrap();
        assert!(d.len() <= 50);
    }
}

#[test]
fn long_patterns_and_many_names() {
    let list = |n: usize, each: &dyn Fn(usize) -> String| (0..n).map(each).collect::<Vec<_>>().join(", ");
    let n = 10_000;
    let fine = [
        format!("fn f(a: [u8; {n}]) -> u8 {{ let [{}] = a; x0 }}", list(n, &|i| format!("x{i}"))),
        format!("fn f(a: [u8; {n}]) -> u8 {{ let [{}, x] = a; x }}", list(n - 1, &|_| "_".into())),
        format!("fn f(a: [u8; 5000]) -> u8 {{ match a {{ [{}] => 1, _ => 2 }} }}", list(5000, &|_| "1".into())),
        format!("fn f(a: [(u8, u8); 1000]) -> u8 {{ let [{}] = a; x0 }}", list(1000, &|i| format!("(_, x{i})"))),
        // Memory once grew with the square of these.
        format!("fn f(a: &str) -> i32 {{ match a {{ {}, _ => 0 }} }}", list(n, &|i| format!("\"k{i}\" => {i}"))),
        format!("fn f(a: &str, b: i32) -> i32 {{ match (a, b) {{ {}, _ => 0 }} }}", list(n, &|i| format!("(\"k{i}\", {}) => {i}", i % 5))),
        format!("fn f(a: f64) -> i32 {{ match a {{ {}, _ => 0 }} }}", list(n, &|i| format!("{i}.5 => {i}"))),
        // And the time with all combinations of these, where a number did not rule out the others.
        format!("fn f(a: u128, b: &str) -> i32 {{ match (a, b) {{ {}, _ => 0 }} }}", list(3000, &|i| format!("({}, \"k{i}\") => {i}", i * 7 % 60))),
        format!("fn f(a: f64, b: &str, c: bool) -> i32 {{ match (a, b) {{ {}, _ => 0 }} }}", list(300, &|i| format!("({}.5, \"k{}\") {} => {i}", i * 7 % 60, i % 90, if i % 3 == 0 { "if c" } else { "" }))),
        format!("enum E {{ {} }} fn f(e: E) -> i32 {{ match e {{ {} }} }}", list(n, &|i| format!("V{i}")), list(n, &|i| format!("E::V{i} => {i}"))),
        format!("struct S {{ {} }} fn f(s: &S) -> i32 {{ s.v9 }}", list(n, &|i| format!("v{i}: i32"))),
        format!("fn g(x: &str) -> &str {{ x }} fn h(x: &str) -> &str {{ x }} fn f() -> usize {{ let a = [h, {}]; a.len() }}", list(n, &|_| "g".into())),
    ];
    let refused = [
        ("unsupported", format!("fn f(a: [(u8, u8); {n}]) -> u8 {{ let [{}] = a; x0 }}", list(n, &|i| format!("(_, x{i})")))),
        ("unsupported", format!("fn f(a: [u8; 16384]) -> u8 {{ let [{}] = a; x0 }}", list(16384, &|i| format!("x{i}")))),
        ("too-large", (0..=n).map(|i| format!("mod m{i} {{}}\n")).collect()),
    ];
    // As much stack as the first thread of a program has; without the optimizer the compiler needs more.
    std::thread::Builder::new().stack_size(if cfg!(debug_assertions) { 64 << 20 } else { 8 << 20 }).spawn(move || {
        let timed = |src: &str| {
            let t = Clock::start();
            let d = compile(src).err();
            assert!(t.elapsed() < Duration::from_secs(10), "slow: {:.60} {:?}", src, t.elapsed());
            d.map(|d| d[0].code)
        };
        for src in &fine { assert_eq!(timed(src), None, "{:.60}", src) }
        for (code, src) in &refused { assert_eq!(timed(src), Some(*code), "{:.60}", src) }
    }).unwrap().join().unwrap();
}

/// Programs made by machines have thousands of types that all lead to each other. Each function once looked at all of them, and
/// so did each helper that it needs.
#[test]
fn types_that_lead_to_each_other() {
    let n = 1000;
    let all = |each: &dyn Fn(usize, usize, usize, usize) -> String| (0..n).map(|i| each(i, i * 7 % n, i * 31 % n, (i + 1) % n)).collect::<String>();
    for src in [
        // Records, compared and copied.
        all(&|i, a, _, c| format!("#[derive(Debug, Clone, PartialEq)] struct S{i} {{ a: Vec<S{c}>, b: Option<Box<S{a}>>, x: i32 }}
            impl S{i} {{ fn sum(&self) -> i32 {{ self.x + self.a.iter().map(|c| c.sum()).sum::<i32>() + self.b.as_ref().map_or(0, |b| b.sum()) }} }}\n"))
            + "fn main() { let s = S0 { a: vec![], b: None, x: 1 }; let t = s.clone(); println!(\"{:?} {} {}\", s, t == s, t.sum()); }",
        // A tree of enums that a function goes through and another one makes anew.
        all(&|i, a, b, c| format!("#[derive(Debug, Clone)] enum N{i} {{ Leaf(i64), One(Box<N{a}>), Two(Box<N{b}>, Box<N{c}>), Many(Vec<N{c}>) }}
            fn count{i}(e: &N{i}) -> i64 {{ match e {{ N{i}::Leaf(v) => *v, N{i}::One(x) => count{a}(x), N{i}::Two(x, y) => count{b}(x) + count{c}(y), N{i}::Many(all) => all.iter().map(count{c}).sum() }} }}
            fn fold{i}(e: N{i}) -> N{i} {{ match e {{ N{i}::Leaf(v) => N{i}::Leaf(v + 1), N{i}::One(x) => N{i}::One(Box::new(fold{a}(*x))), N{i}::Two(x, y) => N{i}::Two(Box::new(fold{b}(*x)), y), N{i}::Many(all) => N{i}::Many(all.into_iter().map(fold{c}).collect()) }} }}\n"))
            + "fn main() { let e = fold0(N0::Many(vec![N1::Leaf(3)])); println!(\"{} {:?}\", count0(&e), e.clone()); }",
        // The same with references.
        all(&|i, a, b, c| format!("#[derive(Debug, Clone, Copy)] enum N{i}<'a> {{ Leaf(i64), One(&'a N{a}<'a>), Two(&'a N{b}<'a>, &'a N{c}<'a>), Many(&'a [N{c}<'a>]) }}
            fn count{i}(e: &N{i}) -> i64 {{ match e {{ N{i}::Leaf(v) => *v, N{i}::One(x) => count{a}(x), N{i}::Two(x, y) => count{b}(x) + count{c}(y), N{i}::Many(all) => all.iter().map(|e| count{c}(e)).sum() }} }}\n"))
            + "fn main() { let l = [N1::Leaf(3)]; let e = N0::Many(&l); println!(\"{} {:?}\", count0(&e), e); }",
    ] {
        let t = Clock::start();
        assert_eq!(compile(&src).err(), None);
        assert!(t.elapsed() < Duration::from_secs(if cfg!(debug_assertions) { 60 } else { 10 }), "slow: {:?} {:.200}", t.elapsed(), src);
    }
}

/// The same looks through aliases, which may stand for something with themselves in it, also for more each time.
#[test]
fn endless_aliases_behind_types() {
    for alias in ["type L = Vec<L>;", "type L = Option<Box<L>>;", "type L = Vec<M>; type M = Vec<L>;", "type L = Box<dyn Fn(L)>;", "type L = Vec<fn(L) -> L>;",
        "type L = Vec<Result<L, [L; 2]>>;", "type G<T> = Vec<G<Vec<T>>>; type L = G<u8>;", "type G<T> = Vec<G<(T, T)>>; type L = G<u8>;"] {
        let src = format!("{alias} #[derive(Clone)] struct B(L); #[derive(Clone)] struct A(Vec<B>); fn f(x: A) {{ let _ = x.clone(); }} fn main() {{}}");
        let t = Clock::start();
        assert_eq!(compile(&src).err().map(|d| d[0].code), Some("recursive-type"), "{alias}");
        assert!(t.elapsed() < Duration::from_secs(5), "slow: {:?} {alias}", t.elapsed());
    }
}

/// A function can have to do with 50,000 types. Whoever meets that limit says so, and not that a method is missing.
#[test]
fn too_many_types() {
    let body = |start: &str, n: usize, each: &dyn Fn(usize) -> String| format!("fn main() {{ {start}\n{} }}", (0..n).map(each).collect::<String>());
    let nearly = |start: &str, line: &dyn Fn(usize) -> String| body(&format!("{start} let mut c: Vec<Box<dyn Fn(i32) -> i32>> = vec![];"), 17_000, &|i| {
        if i < 16_400 { "c.push(Box::new(|x| x + 1));\n".into() } else { line(i) + "\n" }
    });
    for src in [
        // Closures come to the limit soonest, and then it is something else that meets it.
        nearly("let mut m: std::collections::HashMap<u8, Vec<u8>> = Default::default(); let mut s = 0;", &|_| "s += m.iter().map(|(k, v)| v.len() + *k as usize).max().unwrap_or(0);".into()),
        nearly("let v = vec![1u64, 2]; let mut s = 0;", &|_| "s += v.iter().enumerate().map(|(i, x)| x + i as u64).filter(|x| x % 2 == 1).collect::<Vec<_>>().len();".into()),
        body("let mut v: Vec<Box<dyn Fn(i32) -> i32>> = vec![];", 20_000, &|_| "v.push(Box::new(|x| x + 1));\n".into()),
        format!("struct W<const N: usize>([u8; 2]); impl<const N: usize> W<N> {{ fn v(&self) -> usize {{ N }} }} {}", nearly("let mut s = 0;", &|i| format!("s += W::<{i}>([1, 2]).v();"))),
    ] {
        let t = Clock::start();
        assert_eq!(compile(&src).err().map(|d| d[0].code), Some("too-large"), "{:.200}", src);
        assert!(t.elapsed() < Duration::from_secs(if cfg!(debug_assertions) { 60 } else { 10 }), "slow: {:?} {:.200}", t.elapsed(), src);
    }
}

#[test]
fn long_chains_of_declarations_and_huge_types() {
    let chain = |n: usize, each: &dyn Fn(usize) -> String| (1..n).rev().map(each).collect::<String>();
    let deep = format!("{}1{}", "(1 + ".repeat(40), ")".repeat(40));
    // The default stack of a thread; the compiler gives itself more.
    std::thread::Builder::new().stack_size(2 << 20).spawn(move || {
        for n in [40, 60, 63, 64, 65, 2000] {
            for src in [
                format!("{}const C0: i32 = 1; fn f() -> i32 {{ C{} }}", chain(n, &|i| format!("const C{i}: i32 = C{} + 1;\n", i - 1)), n - 1),
                format!("{}const C0: i32 = 1; fn f() -> i32 {{ C{} }}", chain(n, &|i| format!("const C{i}: i32 = C{} / {deep};\n", i - 1)), n - 1),
                format!("{}const C0: usize = 1; fn f() -> [u8; C{}] {{ [0; C1] }}", chain(n, &|i| format!("const C{i}: usize = [0; C{}].len();\n", i - 1)), n - 1),
                format!("{}struct S0 {{ x: i32 }} fn f(s: &S{}) {{}}", chain(n, &|i| format!("struct S{i} {{ s: S{} }}\n", i - 1)), n - 1),
                format!("{}#[derive(Clone)] struct S0 {{ x: i32 }} fn f(s: S{}) {{}}", chain(n, &|i| format!("#[derive(Clone)] struct S{i} {{ s: S{0}, t: S{0} }}\n", i - 1)), n - 1),
                format!("{}struct S0 {{ x: i32 }} fn f(s: &S{}) {{}}", chain(n, &|i| format!("struct S{i} {{ s: [S{}; 1000] }}\n", i - 1)), n - 1),
                format!("fn f(a: &{}u8{}) {{}}", "[".repeat(n), "; 1000]".repeat(n)),
                format!("{}struct S0 {{ x: i32 }} fn f(s: &S{}) {{}}", chain(n, &|i| format!("struct S{i} {{ s: Vec<S{}> }}\n", i - 1)), n - 1),
                format!("{}type A0 = u8; fn f(a: A{}) {{}}", chain(n, &|i| format!("type A{i} = A{};\n", i - 1)), n - 1),
                format!("{}type A0 = u8; fn f(a: &A{}) {{}}", chain(n, &|i| format!("type A{i} = Vec<A{}>;\n", i - 1)), n - 1),
            ] {
                let t = Clock::start();
                let ok = compile(&src).is_ok();
                assert!(t.elapsed() < Duration::from_secs(20), "slow: {n} {:.60}", src);
                // Of constants there may be any number.
                if src.contains(" + 1;") { assert!(ok, "{n} {src:.60}") }
            }
        }
        // In vectors any number of them can lead to each other: who has one looks only at what it needs.
        for n in [200, 258, 600] {
            let d = compile(&format!("{}struct S0 {{ x: i32 }} fn f(s: &S{}) {{}}", chain(n, &|i| format!("struct S{i} {{ s: Vec<S{}> }}\n", i - 1)), n - 1));
            assert_eq!(d.err().map(|d| d[0].code), None, "{n}");
        }
        for t in ["[u8; 1 << 40]", "[u64; usize::MAX]", "[[u64; 1 << 40]; 1 << 40]", "[i32; 1 << 28]"] {
            survive(&format!("fn f() {{ let a: {t} = [0; 1]; }}"));
            survive(&format!("fn g(a: &{t}) {{}} fn f(a: &{t}) {{ g(a); }}"));
            survive(&format!("struct S {{ a: {t} }} fn f(s: S) -> S {{ let i = s.a.len(); s }}"));
        }
        survive("fn f() { let a = [0u64; 1 << 61]; let i = 3; println!(\"{}\", a[i]); }");
    }).unwrap().join().unwrap();
}

/// Types, impls, closures and iterators may stand 128 in each other, as in Rust, and there is room for that on the stack that
/// the compiler gives its threads. What is deeper ends with a message.
#[test]
fn types_as_deep_as_in_rust() {
    let each = |n: usize, f: &dyn Fn(usize) -> String| (1..=n).map(f).collect::<String>();
    let made = move |n: usize| [
        format!("fn main() {{ let v = vec![1].into_iter(){}.collect::<Vec<i32>>(); }}", ".map(|x| x + 1)".repeat(n)),
        format!("fn main() {{ let v = vec![1].into_iter(){}.collect::<Vec<i32>>(); }}", ".filter(|x| *x != 2)".repeat(n / 2)),
        format!("struct S0(i32);\n{}fn main() {{ let x: Vec<S{n}> = vec![]; }}", each(n, &|i| format!("struct S{i}(S{});\n", i - 1))),
        format!("type T0 = i32;\n{}fn main() {{ let x: T{n} = None; }}", each(n, &|i| format!("type T{i} = Option<T{}>;\n", i - 1))),
        format!("fn main() {{ let f0 = || 1;\n{} let x = f{n}(); }}", each(n, &|i| format!("let f{i} = move || f{}() + 1;\n", i - 1))),
        format!("fn f0() -> impl Fn() -> i32 {{ || 1 }}\n{}fn main() {{ let x = f{n}()(); }}", each(n, &|i| format!("fn f{i}() -> impl Fn() -> i32 {{ let g = f{}(); move || g() + 1 }}\n", i - 1))),
        format!("struct G<T>(T); trait V {{ fn v(&self) -> i32; }} impl V for i32 {{ fn v(&self) -> i32 {{ *self }} }} impl<T: V> V for G<T> {{ fn v(&self) -> i32 {{ self.0.v() + 1 }} }}\nfn main() {{ let x0 = 1;\n{} x{n}.v(); }}", each(n, &|i| format!("let x{i} = G(x{});\n", i - 1))),
    ];
    std::thread::Builder::new().stack_size(8 << 20).spawn(move || {
        for src in made(120) { if let Err(d) = compile(&src) { panic!("{:.90}: {:?}", src, d[0]) } }
        for src in made(400) { survive(&src) }
        // The first that is too much is told from a type that nobody knows.
        for n in 127..=130 { let d = compile(&made(n)[0]); assert_eq!(d.as_ref().err().map(|d| d[0].code), Some("too-deep"), "{n}") }
    }).unwrap().join().unwrap();
}

/// Macros may stand as deep in each other as in rustc, which counts those of its own too: so many calls work, and one more
/// is an error. Each number is what rustc 1.100.1 said.
#[test]
fn macros_as_deep_as_in_rust() {
    // As in `long_patterns_and_many_names`; with the optimizer, 2 MB are enough.
    std::thread::Builder::new().stack_size(if cfg!(debug_assertions) { 64 << 20 } else { 8 << 20 }).spawn(|| {
        for (n, body) in [
            (127, "1 + @"), (127, "{ 1 + @ }"), (127, "{ let y = @; y + 1 }"), (127, "id(@)"), (127, "if yes() { 1 + @ } else { 0 }"), (127, "(|| 1 + @)()"), (127, "match 1 { 1 => 1 + @, _ => 0 }"),
            (127, "((1 + @))"), (127, "{ let mut s = 0; for _ in 0..1 { s += @; } s }"), (127, "-(-@ - 1)"),
            (42, "{ println!(\"{}\", @); 1 }"), (42, "{ eprint!(\"{}\", @); 1 }"), (42, "format!(\"{}\", @).len() as i32"), (63, "vec![@][0]"), (63, "vec![@; 1][0]"),
            (42, "{ assert!(true, \"{}\", @); 1 }"), (63, "{ assert_eq!(@, 1); 1 }"), (42, "{ assert_ne!(1, 2, \"{}\", @); 1 }"), (31, "{ debug_assert!(true, \"{}\", @); 1 }"),
            (42, "{ debug_assert_eq!(@, 1); 1 }"), (31, "{ debug_assert_eq!(1, 1, \"{}\", @); 1 }"), (42, "{ if no() { panic!(\"{}\", @) } 1 }"), (21, "{ if no() { todo!(\"{}\", @) } 1 }"),
            (18, "{ if no() { unreachable!(\"{}\", @) } 1 }"), (63, "matches!(@, 1) as i32"), (42, "{ use std::fmt::Write; let mut s = String::new(); write!(s, \"{}\", @).unwrap(); 1 }"),
        ] {
            let made = |n: usize| compile(&format!("fn id(x: i32) -> i32 {{ x }} fn yes() -> bool {{ true }} fn no() -> bool {{ false }}
                macro_rules! m {{ () => {{ 1 }}; ($x:tt $($r:tt)*) => {{ {} }} }} fn main() {{ let _ = m!({}); }}", body.replace('@', "m!($($r)*)"), "x ".repeat(n)));
            if let Err(d) = made(n) { panic!("{n} times {body}: {:?}", d[0]) }
            let d = made(n + 1).err().unwrap_or_else(|| panic!("{} times {body}", n + 1));
            assert!(d[0].message.contains("nested too deeply"), "{body}: {:?}", d[0]);
        }
        // What is too much in each of them ends with a message.
        for open in ["(", "{", "[", "id(", "-", "if yes() {", "{ let x = ", "match 1 { _ => ", "1 + ("] {
            let shut: String = open.chars().rev().filter_map(|c| match c { '(' => Some(")"), '{' => Some("}"), '[' => Some("]"), _ => None }).collect();
            for k in [2, 5, 9] {
                survive(&format!("fn id(x: i32) -> i32 {{ x }} fn yes() -> bool {{ true }} macro_rules! m {{ () => {{ 1 }}; ($x:tt $($r:tt)*) => {{ {}m!($($r)*){} }} }} fn main() {{ let _ = m!({}); }}",
                    open.repeat(k), shut.repeat(k), "x ".repeat(127)));
            }
        }
    }).unwrap().join().unwrap();
}

/// Each function also has those in it that stand deeper, so these are more blocks than there are numbers for.
#[test]
fn functions_nested_too_deeply() {
    for n in [62, 100, 1000] {
        let d = compile(&("fn a() {".repeat(n) + &"}".repeat(n) + " fn main() {}")).err().unwrap();
        assert!(d.iter().all(|d| ["too-deep", "unsupported"].contains(&d.code)), "{n}: {:?}", d[0]);
    }
}

/// The value of one that was looked at before is kept, but it counts with all that it is built from.
#[test]
fn the_order_of_constants_does_not_matter() {
    std::thread::Builder::new().stack_size(8 << 20).spawn(|| {
        for (ty, value) in [("i32", "C# + 1"), ("usize", "[0; C#].len()"), ("[usize; 2]", "[C#[0] + 1, 2]")] {
            let first = if ty.starts_with('[') { "[1, 2]" } else { "1" };
            for n in (40..90).step_by(7).chain([400]) {
                let one = |i: usize| format!("const C{i}: {ty} = {};\n", value.replace('#', &(i - 1).to_string()));
                let (up, down) = ((1..n).map(one).collect::<String>(), (1..n).rev().map(one).collect::<String>());
                for all in [up, down] { assert!(compile(&format!("const C0: {ty} = {first};\n{all}fn f() -> {ty} {{ C{} }}", n - 1)).is_ok(), "{value}: {n}") }
            }
        }
    }).unwrap().join().unwrap();
}

#[test]
fn unscanned_leading_lines() {
    survive_unscanned("#[inline]\n\nfn f() { let x = 1; let y = &x; }");
}
