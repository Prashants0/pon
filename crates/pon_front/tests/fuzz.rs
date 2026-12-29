//! Random programs with loose typing, compared with rustc: we must never
//! accept what it rejects, should accept what it accepts, and must behave the
//! same. `PON_FUZZ_SEED` and `PON_FUZZ_ROUNDS` choose what to run.
mod common;
use common::*;
use std::fmt::Write;

/// Errors for what Rust accepts and the language leaves out. Rust only warns of a doc
/// comment before an expression.
const LIMITS: [&str; 4] = ["unsupported", "no-value", "too-deep", "doc-comment"];

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ z >> 30).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ z >> 27).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ z >> 31
    }
    fn below(&mut self, n: usize) -> usize { (self.next() % n as u64) as usize }
    fn chance(&mut self, percent: usize) -> bool { self.below(100) < percent }
    fn pick<T: Copy>(&mut self, s: &[T]) -> T { s[self.below(s.len())] }
}

const INTS: [&str; 9] = ["i32", "u32", "i64", "u64", "usize", "u8", "i8", "i16", "isize"];
const TYPES: [&str; 20] = [
    "i32", "i32", "i32", "u32", "i64", "u64", "usize", "usize", "u8", "i8", "u16", "bool", "bool", "bool", "f64", "f64", "P", "P", "Q", "[i32; 3]",
];
/// `P` is Copy, `Q` moves.
const DECLS: &str = "\
#[derive(Clone, Copy, PartialEq, Debug)] struct P { x: i32, y: u8 }
#[derive(Clone, PartialEq, Debug)] struct Q { a: P, b: [i32; 3], c: f64, d: P }
const K: i32 = 1 << 4;
const LEN: usize = 3;
impl P { fn sum(&self) -> i32 { self.x / 2 + self.y as i32 } fn put(&mut self, x: i32) -> i32 { let old = self.x; self.x = x; old } fn with(mut self, y: u8) -> P { self.y = y; self } }
impl Q { fn eat(self) -> f64 { self.c } fn look(&self) -> i32 { self.b[1] ^ self.a.x } fn part(self) -> P { self.d } fn set(&mut self, i: usize, x: i32) { self.b[i % LEN] = x; } }
fn total(v: &[i32]) -> i32 { let mut t = 0; for i in 0..v.len() { t = v[i].wrapping_add(t); } t }
fn fill(v: &mut [i32], x: i32) -> usize { for i in 0..v.len() { v[i] = x; } v.len() }
fn bump(x: &mut i32, by: &i32) -> i32 { *x = x.wrapping_add(*by); *x }
";
fn is_number(ty: &str) -> bool { ty == "f64" || INTS.contains(&ty) || ty == "u16" }

#[derive(Clone)]
struct Var { name: String, ty: &'static str, mutable: bool }

struct Gen {
    r: Rng,
    vars: Vec<Var>,
    fns: Vec<(Vec<&'static str>, &'static str)>,
    ret: &'static str,
    /// For each enclosing loop, the type `break` should give ("" for `while`).
    loops: Vec<&'static str>,
    names: usize,
    /// Percent of places that ignore the type they should have.
    sloppy: usize,
    /// Avoid the commonest reasons for rejection, so that more programs run.
    careful: bool,
}

impl Gen {
    fn ty(&mut self) -> &'static str { self.r.pick(&TYPES) }

    fn literal(&mut self, ty: &str) -> String {
        if ty == "bool" { return self.r.pick(&["true", "false"]).into() }
        match ty {
            "()" => return "()".into(),
            "f64" => return self.r.pick(&["1.5", "2.0", "1e3", "0.1", "0.0", "2.", "3f64", "f64::NAN", "-1.25"]).into(),
            "P" => return format!("P {{ x: {}, y: {} }}", self.literal("i32"), self.literal("u8")),
            "Q" => return format!("Q {{ b: {}, a: {}, d: {}, c: {} }}", self.literal("[i32; 3]"), self.literal("P"), self.literal("P"), self.literal("f64")),
            "[i32; 3]" => {
                if self.r.chance(30) { return format!("[{}; {}]", self.literal("i32"), self.r.pick(&["3", "LEN", "LEN + 0"])) }
                return format!("[{}, {}, {}]", self.literal("i32"), self.literal("i32"), self.literal("i32"));
            }
            "i32" if self.r.chance(5) => return self.r.pick(&["K", "i32::MAX", "i32::MIN"]).into(),
            _ => {}
        }
        let v = match self.r.below(12) {
            0 => "2147483647", 1 => "4294967295", 2 => "2147483648", 3 => "0xFF", 4 => "0", 5 => "1", _ => "",
        };
        let v = if self.careful && (v.starts_with("21474836") || v.starts_with("42")) && ty != "u64" || self.careful && v == "0xFF" { "77" } else { v };
        let mut s = if v.is_empty() { self.r.below(9).to_string() } else { v.to_string() };
        if self.r.chance(12) || self.careful && s.len() > 9 { s += ty }
        if self.r.chance(8) && (!self.careful || ty.starts_with('i')) { s = format!("-{s}") }
        s
    }

    fn var(&mut self, ty: &str, need_mut: bool) -> Option<String> {
        let fit: Vec<usize> = (0..self.vars.len())
            .filter(|&i| self.vars[i].ty == ty && (!need_mut || self.vars[i].mutable || !self.careful && i % 16 == 5)).collect();
        if fit.is_empty() { return None }
        let i = self.r.pick(&fit);
        Some(self.vars[i].name.clone())
    }

    fn expr(&mut self, ty: &'static str, depth: usize) -> String {
        let ty = if self.r.chance(self.sloppy) { self.ty() } else { ty };
        if depth == 0 || self.r.chance(20) {
            if self.r.chance(65) && let Some(v) = self.var(ty, false) {
                let copy = ty != "Q" || self.r.chance(if self.careful { 3 } else { 60 });
                return if copy { v } else { v + ".clone()" };
            }
            return self.literal(ty);
        }
        let d = depth - 1;
        if self.r.chance(if ty == "bool" || !is_number(ty) { 60 } else { 25 }) && let Some(e) = self.values(ty, d) { return e }
        if !is_number(ty) && ty != "bool" && ty != "()" {
            return match self.r.below(5) {
                0 => { let c = self.expr("bool", d); format!("if {c} {} else {}", self.block(ty, d), self.block(ty, d)) }
                1 => self.block(ty, d),
                2 => self.counted_loop(ty, d),
                3 => self.call(ty, d),
                _ => self.expr(ty, 0),
            };
        }
        // Whole numbers have more operators.
        let fits = ty != "f64" || !self.careful;
        match self.r.below(20) {
            0..=5 if ty == "bool" => {
                let t = if self.careful { self.r.pick(&["i32", "u8", "f64", "i64", "isize", "u64"]) } else { self.ty() };
                let op = self.r.pick(&["==", "!=", "<", "<=", ">", ">="]);
                format!("({} {op} {})", self.expr(t, d), self.expr(t, d))
            }
            6 | 7 if ty == "bool" => format!("{} {} {}", self.expr(ty, d), self.r.pick(&["&&", "||"]), self.expr(ty, d)),
            8 if ty == "bool" => format!("!{}", self.expr(ty, d)),
            0..=3 if ty != "()" => {
                let op = if ty == "bool" { self.r.pick(&["&", "|", "^"]) } else {
                    self.r.pick(&["+", "+", "-", "*", "/", "%", "&", "|", "^"][..if fits { 9 } else { 6 }])
                };
                let (a, b) = (self.expr(ty, d), self.expr(ty, d));
                if self.r.chance(50) { format!("({a} {op} {b})") } else { format!("{a} {op} {b}") }
            }
            4 if ty != "()" && fits && (!self.careful || ty != "bool") => {
                let t = self.r.pick(&INTS);
                format!("({} {} {})", self.expr(ty, d), self.r.pick(&["<<", ">>"]), self.expr(t, d))
            }
            5 | 6 if ty != "()" && (!self.careful || ty != "bool") => {
                let t = if self.careful { self.r.pick(&["i32", "u8", "f64", "i64", "isize", "u64", "bool"][..if ty == "f64" { 6 } else { 7 }]) } else { self.ty() };
                let e = self.expr(t, d);
                if self.r.chance(60) { format!("(({e}) as {ty})") } else { format!("({e} as {ty})") }
            }
            7 if ty != "()" && fits && (!self.careful || ty != "bool") => {
                let m = self.r.pick(&["add", "sub", "mul"]);
                let a = self.expr(ty, d);
                let a = if self.careful { format!("{{ let a: {ty} = {a}; a }}") } else { a };
                let a = if self.r.chance(80) { format!("({a})") } else { a };
                format!("{a}.wrapping_{m}({})", self.expr(ty, d))
            }
            8 if !self.careful || ty.starts_with('i') || ty == "f64" => format!("-{}", self.expr(ty, d)),
            9 if ty != "()" && fits => format!("!{}", self.expr(ty, d)),
            10 | 11 => {
                let c = self.expr("bool", d);
                let (a, b) = (self.block(ty, d), self.block(ty, d));
                if self.r.chance(70) { format!("if {c} {a} else {b}") } else {
                    let c2 = self.expr("bool", d);
                    format!("if {c} {a} else if {c2} {b} else {}", self.block(ty, d))
                }
            }
            12 => self.block(ty, d),
            13 | 14 if !self.fns.is_empty() => self.call(ty, d),
            15 if self.r.chance(if self.careful { 15 } else { 35 }) => {
                let ret = self.ret;
                match self.r.below(4) {
                    0 if !self.loops.is_empty() => {
                        let t = self.loops[self.loops.len() - 1];
                        if t.is_empty() { "break".into() } else { format!("break {}", self.expr(t, d)) }
                    }
                    1 if !self.loops.is_empty() => "continue".into(),
                    2 => "panic!(\"stop\")".into(),
                    _ => if ret == "()" { "return".into() } else { format!("return {}", self.expr(ret, d)) },
                }
            }
            16 => self.counted_loop(ty, d),
            17 if ty == "()" => self.assign(d),
            _ => format!("({})", self.expr(ty, d)),
        }
    }

    fn call(&mut self, ty: &'static str, d: usize) -> String {
        let fit: Vec<usize> = (0..self.fns.len()).filter(|&i| self.fns[i].1 == ty).collect();
        if fit.is_empty() { return self.expr(ty, d) }
        let f = self.r.pick(&fit);
        let params = self.fns[f].0.clone();
        let args: Vec<String> = params.iter().map(|p| self.expr(p, d)).collect();
        format!("f{f}({})", args.join(", "))
    }

    /// An index that is mostly in range.
    fn index(&mut self, d: usize) -> String {
        if self.r.chance(40) { return self.r.pick(&["0", "1", "2", "LEN - 1"]).into() }
        let i = self.expr("usize", d.min(1));
        if self.r.chance(90) { format!("({i}) % LEN") } else { i }
    }

    /// A place of type `ty` in some variable.
    fn place(&mut self, ty: &str, need_mut: bool, d: usize) -> Option<String> {
        Some(match (ty, self.r.below(4)) {
            ("i32", 0) => self.var("P", need_mut)? + ".x",
            ("i32", 1) => self.var("Q", need_mut)? + ".a.x",
            ("i32", 2) => { let v = self.var("[i32; 3]", need_mut)?; format!("{v}[{}]", self.index(d)) }
            ("i32", _) => { let v = self.var("Q", need_mut)?; format!("{v}.b[{}]", self.index(d)) }
            ("u8", 0) => self.var("Q", need_mut)? + ".d.y",
            ("u8", _) => self.var("P", need_mut)? + ".y",
            ("f64", _) => self.var("Q", need_mut)? + ".c",
            ("P", n) => self.var("Q", need_mut)? + if n < 2 { ".a" } else { ".d" },
            ("[i32; 3]", _) => self.var("Q", need_mut)? + ".b",
            _ => return None,
        })
    }

    /// Structs, arrays, methods and references.
    fn values(&mut self, ty: &'static str, d: usize) -> Option<String> {
        if self.r.chance(35) { return self.place(ty, false, d) }
        let n = self.r.below(6);
        let mutable = n % 2 == 0;
        Some(match ty {
            "i32" => match n {
                0 => { let v = self.var("P", true)?; format!("{v}.put({})", self.expr("i32", d)) }
                1 => format!("({}).sum()", self.expr("P", d)),
                2 => { let (a, b) = (self.place("i32", true, d)?, self.place("i32", false, d)?); format!("bump(&mut {a}, &{b})") }
                3 => format!("total(&{})", self.expr("[i32; 3]", d)),
                4 => format!("{}.look()", self.var("Q", false)?),
                _ => { let a = self.var("i32", true)?; format!("bump(&mut {a}, &({}))", self.expr("i32", d)) }
            },
            "usize" => match n {
                0 | 1 => { let v = self.var("[i32; 3]", true)?; format!("fill(&mut {v}, {})", self.expr("i32", d)) }
                2 => format!("({}).len()", self.expr("[i32; 3]", d)),
                _ => { let v = self.var("Q", mutable)?; format!("{v}.b.len()") }
            },
            "f64" => match n {
                0 => format!("({}).eat()", self.expr("Q", d)),
                1 | 2 => format!("({}).{}()", self.expr(ty, d), self.r.pick(&["abs", "sqrt", "floor", "round", "trunc"])),
                3 => { let t = self.r.pick(&INTS); format!("(({}) as f64)", self.expr(t, d)) }
                _ => return None,
            },
            "bool" => {
                let t = self.r.pick(&["P", "Q", "[i32; 3]", "f64"]);
                format!("({} {} {})", self.expr(t, d), self.r.pick(&["==", "!="]), self.expr(t, d))
            }
            "P" => match n {
                0 | 1 => format!("P {{ x: {}, y: {} }}", self.expr("i32", d), self.expr("u8", d)),
                2 => format!("P {{ y: {}, x: {} }}", self.expr("u8", d), self.expr("i32", d)),
                3 => format!("({}).with({})", self.expr("P", d), self.expr("u8", d)),
                _ => format!("({}).part()", self.expr("Q", d)),
            },
            "Q" => format!("Q {{ a: {}, c: {}, b: {}, d: {} }}", self.expr("P", d), self.expr("f64", d), self.expr("[i32; 3]", d), self.expr("P", d)),
            "[i32; 3]" if n < 4 => format!("[{}, {}, {}]", self.expr("i32", d), self.expr("i32", d), self.expr("i32", d)),
            "[i32; 3]" => format!("[{}; LEN]", self.expr("i32", d)),
            _ => return None,
        })
    }

    fn counted_loop(&mut self, ty: &'static str, d: usize) -> String {
        self.names += 1;
        let i = format!("i{}", self.names);
        self.loops.push(ty);
        let base = self.vars.len();
        let body = self.stmts(d, 2);
        if !self.r.chance(10) { self.vars.truncate(base) }
        let v = if ty == "()" { String::new() } else { self.expr(ty, d) };
        self.vars.truncate(base);
        self.loops.pop();
        format!("{{ let mut {i} = 0; loop {{ {i} += 1; if {i} > {} {{ break {v} }} {body} }} }}", self.r.below(4))
    }

    fn assign(&mut self, d: usize) -> String {
        let ty = self.ty();
        let v = if self.r.chance(50) { self.place(ty, true, d) } else { self.var(ty, true) };
        let Some(v) = v else { return "()".into() };
        if self.r.chance(50) || ty != "bool" && !is_number(ty) { return format!("{v} = {}", self.expr(ty, d)) }
        let op = if ty == "bool" { self.r.pick(&["&", "|", "^"]) } else {
            let few = if ty == "f64" && self.careful { 5 } else { 10 };
            self.r.pick(&["+", "-", "*", "/", "%", "&", "|", "^", "<<", ">>"][..few])
        };
        let t = if op == "<<" || op == ">>" { self.r.pick(&INTS) } else { ty };
        format!("{v} {op}= {}", self.expr(t, d))
    }

    fn block(&mut self, ty: &'static str, d: usize) -> String {
        let base = self.vars.len();
        let n = self.r.below(3);
        let s = self.stmts(d, n);
        let tail = if ty == "()" && self.r.chance(70) || !self.careful && self.r.chance(3) { String::new() } else { self.expr(ty, d) };
        self.vars.truncate(base);
        format!("{{ {s} {tail} }}")
    }

    fn stmts(&mut self, d: usize, n: usize) -> String {
        let mut s = String::new();
        for _ in 0..n { s += &self.stmt(d); s.push(' ') }
        s
    }

    fn stmt(&mut self, d: usize) -> String {
        match self.r.below(20) {
            0..=6 => {
                let ty = if self.r.chance(4) { "()" } else { self.ty() };
                self.names += 1;
                let name = if self.r.chance(15) && !self.vars.is_empty() { self.vars[self.r.below(self.vars.len())].name.clone() }
                    else { format!("v{}", self.names) };
                let mutable = self.r.chance(50);
                let m = if mutable { "mut " } else { "" };
                let ann = if self.r.chance(35) { format!(": {ty}") } else { String::new() };
                let s = if self.r.chance(15) {
                    let (a, b, c) = (self.expr("bool", d), self.expr(ty, d), self.expr(ty, d));
                    match self.r.below(3) {
                        0 => format!("let {m}{name}{ann}; {name} = {b};"),
                        1 => format!("let {m}{name}{ann}; if {a} {{ {name} = {b}; }} else {{ {name} = {c} }}"),
                        _ => format!("let {m}{name}{ann}; if {a} {{ {name} = {b}; }}"),
                    }
                } else {
                    format!("let {m}{name}{ann} = {};", self.expr(ty, d))
                };
                self.vars.push(Var { name, ty, mutable });
                s
            }
            7..=10 => format!("{};", self.assign(d)),
            11 | 12 => {
                let t = self.ty();
                let t = if t == "bool" || is_number(t) { t } else { "i32" };
                format!("println!(\"{{}} {{}}\", {}, {});", self.expr(t, d), self.expr("i32", d))
            }
            13 => {
                let c = self.expr("bool", d);
                let a = self.block("()", d);
                if self.r.chance(50) { format!("if {c} {a}") } else { format!("if {c} {a} else {}", self.block("()", d)) }
            }
            14 => {
                self.names += 1;
                let i = format!("i{}", self.names);
                let c = self.expr("bool", d);
                self.loops.push("");
                let base = self.vars.len();
                let b = self.stmts(d, 2);
                self.vars.truncate(base);
                self.loops.pop();
                format!("let mut {i} = 0; while {i} < {} && {c} {{ {i} += 1; {b} }}", self.r.below(5))
            }
            15 => {
                let t = self.ty();
                let (a, b) = (self.expr(t, d), self.expr(t, d));
                format!("assert_{}!({a}, {b});", self.r.pick(&["eq", "ne"]))
            }
            16 => format!("assert!({});", self.expr("bool", d)),
            18 => {
                self.names += 1;
                let i = format!("i{}", self.names);
                let base = self.vars.len();
                let ty = self.r.pick(&["i32", "u8", "usize"]);
                let (head, ty) = match self.r.below(3) {
                    0 => (format!("({})", self.expr("[i32; 3]", d)), "i32"),
                    1 => { let from = self.literal(ty); (format!("{from}..={from}"), ty) }
                    _ => (format!("{}..{}", self.r.below(3), self.r.below(6)), ty),
                };
                self.loops.push("");
                self.vars.push(Var { name: i.clone(), ty, mutable: false });
                let b = self.stmts(d, 2);
                self.vars.truncate(base);
                self.loops.pop();
                format!("for {i} in {head} {{ {b} }}")
            }
            17 if d > 0 => format!("{} ", self.counted_loop("()", d - 1)),
            _ => {
                let t = self.ty();
                format!("{};", self.expr(t, d))
            }
        }
    }

    fn program(seed: u64) -> String {
        let mut g = Gen { r: Rng(seed), vars: vec![], fns: vec![], ret: "()", loops: vec![], names: 0, sloppy: 0, careful: false };
        g.careful = g.r.chance(70);
        g.sloppy = if g.careful { 0 } else { g.r.pick(&[0, 1, 3]) };
        let mut out = String::from(DECLS);
        for f in 0..2 + g.r.below(3) {
            g.ret = g.ty();
            let params: Vec<&'static str> = (0..g.r.below(4)).map(|_| g.ty()).collect();
            g.vars = params.iter().enumerate().map(|(i, &ty)| Var { name: format!("p{i}"), ty, mutable: i % 2 == 0 }).collect();
            let list: Vec<String> =
                params.iter().enumerate().map(|(i, t)| format!("{}p{i}: {t}", if i % 2 == 0 { "mut " } else { "" })).collect();
            let ret = g.ret;
            let body = g.block(ret, 3);
            writeln!(out, "fn f{f}({}) -> {ret} {body}", list.join(", ")).unwrap();
            g.fns.push((params, ret));
        }
        out += "fn main() {\n";
        g.ret = "()";
        g.vars.clear();
        for f in 0..g.fns.len() {
            let (params, ret) = g.fns[f].clone();
            let args: Vec<String> = params.iter().map(|&p| {
                if g.r.chance(50) || !INTS.contains(&p) { g.literal(p) } else { g.r.below(100).to_string() }
            }).collect();
            let call = format!("f{f}({})", args.join(", "));
            let _ = match ret {
                "P" => writeln!(out, "    let p = {call}; println!(\"{{}} {{}}\", p.x, p.y);"),
                "Q" => writeln!(out, "    let q = {call}; println!(\"{{}} {{}} {{}} {{}}\", q.a.x, q.d.y, q.c, total(&q.b));"),
                "[i32; 3]" => writeln!(out, "    println!(\"{{}}\", total(&{call}));"),
                _ => writeln!(out, "    println!(\"{{}}\", {call});"),
            };
        }
        out + "}\n"
    }
}

/// rustc breaks long assertion texts into lines and adds some parentheses; we do not.
fn squash(end: &End) -> End {
    let mut end = end.clone();
    if let End::Panic(_, _, m) = &mut end { m.retain(|c| !c.is_whitespace() && !matches!(c, '(' | ')' | ',')) }
    end
}

#[test]
fn random_programs_agree_with_rustc() {
    if !have_rustc() { return }
    let mut hunt = Hunt::default();
    let env = |n: &str, d: u64| std::env::var(n).ok().and_then(|v| v.parse().ok()).unwrap_or(d);
    let (seed, rounds, dir) = (env("PON_FUZZ_SEED", 1), env("PON_FUZZ_ROUNDS", 1), temp_dir(&format!("fuzz{}", env("PON_FUZZ_SEED", 1))));
    let mut codes = std::collections::BTreeMap::new();
    let (mut bad, mut both, mut neither, mut odd) = (0, 0, 0, 0);
    for round in 0..rounds {
        let srcs: Vec<String> = (0..400).map(|i| Gen::program((seed + round) << 32 | i)).collect();
        let theirs = rustc_rejects(&srcs, &dir);
        let mut shared = Vec::new();
        for (src, their) in srcs.iter().zip(&theirs) {
            let Some(ours_p) = hunt.check(src, their.as_deref()) else { continue };
            match (ours_p, their) {
                (Ok(p), None) => if let Some(end) = hunt.interpret(&p, 3_000_000) { shared.push((src.clone(), end)) },
                (Err(d), Some(e)) => {
                    if std::env::var("PON_FUZZ_SHOW").is_ok_and(|c| c == d[0].code) { eprintln!("== {d:?}\n== {e}\n{src}") } neither += 1; *codes.entry(d[0].code).or_insert(0) += 1 }
                (Ok(_), Some(e)) => { bad += 1; hunt.accepted(e, src) }
                // Valid Rust, but outside the language or pointless.
                (Err(d), None) if matches!(d[0].code, "unsupported" | "no-value" | "assign-while-borrowed") => odd += 1,
                (Err(d), None) => { bad += 1; hunt.note(&format!("refused {}", d[0].code), src) }
            }
        }
        shared.retain(|(_, (_, end))| *end != End::GaveUp);
        both += shared.len();
        let list: Vec<String> = shared.iter().map(|s| s.0.clone()).collect();
        for ((src, ours), theirs) in shared.iter().zip(hunt.runs(&list, &dir)) {
            if theirs.1 != End::GaveUp && (ours.0 != theirs.0 || !same_end(&squash(&ours.1), &squash(&theirs.1))) { bad += 1; hunt.note("differs", src) }
        }
    }
    eprintln!("{both} accepted by both and run, {neither} rejected by both, {odd} not supported, {bad} disagreements; {codes:?}");
    hunt.finish(&temp_dir("reduce_fuzz"));
    assert_eq!(bad, 0);
}

/// Small edits to valid programs: whatever we still accept must still be Rust,
/// and behave the same. This finds differences in parsing.
#[test]
fn accepted_edits_agree_with_rustc() {
    if !have_rustc() { return }
    let mut hunt = Hunt::default();
    let env = |n: &str, d: u64| std::env::var(n).ok().and_then(|v| v.parse().ok()).unwrap_or(d);
    let seed = env("PON_FUZZ_SEED", 1);
    let dir = temp_dir(&format!("edits{seed}"));
    let words = [
        "{", "}", "(", ")", ";", ",", ":", ".", "=", "==", "<", "<=", ">", "+", "-", "!", "&", "|", "&&", "||", "^", "<<", ">>", "/", "%", "*", "as", "as u32",
        "as i32", "as (i32)", "if", "else", "else {}", "while", "loop", "break", "continue", "return", "let", "let _ =", "mut", "x", "y", "_", "1", "1u32", "0x_f",
        "1_", "-1", "2147483648", "()", "true", "{}", "{1}", "(x)", "{x}", "/// a\n", "//! a\n", "// a\n", "/* a */", "/** a */", "/*! a */", ";;", "pub", "#[inline]",
        "if x {1} else {2}", "loop { break }", "loop { break 1 }", "return;", "panic!()", "println!()", "println!(\"{x}\")", "assert!(true)", "unit()",
        ".wrapping_add(1)", ".wrapping_add(1i32)", "x = 1;", "x += 1;", "let x = 1;", "let x;", "let mut x: i32 = 1;", "fn", "fn z() {}", "\n", " ", "\"a\"",
        "&", "&mut", "&a", "&mut p", "*", ".x", ".y", ".len()", ".clone()", "[0]", "[1]", "[i]", "[1, 2, 3]", "[0; 3]", "[i32; 3]", "[", "]", "p", "a", "self", "&self", "&mut self", "Self",
        "for i in 0..2 {}", "for x in a {}", "in", "..", "..=", "1.5", "2.", "1e3", "f64", "u8", "i8", "as f64", "as usize", "usize", "i32::MAX", "f64::NAN", ".abs()", ".sqrt()", "{:?}", "{:.1}",
        "const N: i32 = 2;", "const N: usize = 2;", "N", "struct Q { x: i32 }", "struct Q;", "#[derive(Clone)]", "#[derive(Clone, Copy)]", "#[derive(PartialEq)]", "impl P {}", "P::new(1, 2)", "P { x: 1, y: 2 }",
        "a = a;", "p = p;", "let q = p;", "let q = a;", "p.x = 1;", "a[0] = 1;", "a[1] += a[0];", "p.add(p.x);", "drop", "x: ", "y: ", "x, ", "'a", "mut x",
    ];
    let mut r = Rng(seed);
    let whole: Vec<&str> = include_str!("programs.txt").split("//#").skip(1).map(|p| p.split_once('\n').unwrap().1).collect();
    let bodies: Vec<String> = include_str!("bodies.txt").lines().filter(|l| !l.starts_with("//") && !l.is_empty()).map(|b| {
        format!("{HELPERS}fn unit() {{}}\nfn main() {{\n{}\n}}", b.replace("\\N", "\n"))
    }).collect();
    for _ in 0..env("PON_FUZZ_ROUNDS", 1) {
        let (mut srcs, mut refused, mut false_errors) = (Vec::new(), Vec::new(), 0);
        while srcs.len() < 600 {
            let program = r.chance(40);
            let from = if program { r.pick(&whole) } else { &bodies[r.below(bodies.len())] };
            let mut s = from.to_string();
            let first = s.rfind("fn main() {\n").unwrap_or(0).min(s.len() - 1);
            let first = if r.chance(if program { 80 } else { 10 }) { 0 } else { first };
            for _ in 0..1 + r.below(3) {
                // Edit at token boundaries.
                let cuts: Vec<usize> = (first..s.len()).filter(|&i| s.is_char_boundary(i) && {
                    let b = s.as_bytes();
                    i == 0 || !(b[i - 1].is_ascii_alphanumeric() && b[i].is_ascii_alphanumeric())
                }).collect();
                let i = r.below(cuts.len());
                let at = cuts[i];
                let end = cuts[(i + 1 + r.below(3)).min(cuts.len() - 1)];
                let w = r.pick(&words);
                match r.below(5) {
                    0 => s.replace_range(at..end, ""),
                    1 => s.replace_range(at..end, &format!(" {w} ")),
                    2 => { let t = s[at..end].to_string(); s.insert_str(at, &t) }
                    3 => s.insert_str(at, w),
                    _ => s.insert_str(at, &format!(" {w} ")),
                }
            }
            if s == *from || !s.contains("fn main()") { continue }
            let Some(ours) = hunt.check(&s, None) else { continue };
            match ours {
                Ok(_) => srcs.push(s),
                Err(d) if refused.len() < 300 && !d.iter().any(|d| LIMITS.contains(&d.code)) => refused.push((s, d)),
                _ => {}
            }
        }
        // Errors that are not about the limits of the language must be errors in Rust too.
        // Check semantically invalid programs together. A syntax error can
        // stop rustc before it gets to any sibling file, so isolate those.
        let (syntax, semantic): (Vec<_>, Vec<_>) = refused.iter().partition(|(_, ds)| ds.iter().any(|d| {
            matches!(d.code, "syntax" | "missing-semicolon" | "bad-token" | "unclosed-string" | "bad-escape")
        }));
        let group: Vec<_> = semantic.iter().map(|(s, _)| s.clone()).collect();
        for ((s, d), error) in semantic.iter().zip(rustc_rejects(&group, &dir)) {
            if let Some(e) = error { hunt.record(&e, d[0].code) }
            else if rustc_accepts(s, &dir, 0).is_ok() {
                false_errors += 1;
                hunt.note(&format!("refused {}", d[0].code), s);
            }
        }
        std::thread::scope(|t| {
            let check = |n: usize| {
                let (syntax, dir) = (&syntax, &dir);
                move || syntax.iter().enumerate().skip(n).step_by(2).map(|(i, (s, _))| {
                    let error = rustc_accepts(s, dir, i).err().map(|text| text.strip_prefix("error").unwrap_or(&text).lines().next().unwrap_or("").to_owned());
                    (i, error)
                }).collect::<Vec<_>>()
            };
            for part in [0, 1].map(|n| t.spawn(check(n))) {
                for (i, error) in part.join().unwrap() {
                    let (src, ds) = syntax[i];
                    if let Some(e) = error { hunt.record(&e, ds[0].code) }
                    else { false_errors += 1; hunt.note(&format!("refused {}", ds[0].code), src) }
                }
            }
        });
        let theirs = rustc_rejects(&srcs, &dir);
        for (s, e) in srcs.iter().zip(&theirs) { if let Some(e) = e { hunt.record(e, "accepted"); hunt.accepted(e, s) } }
        let wrong = theirs.iter().flatten().count();
        let mut ran: Vec<_> = srcs.iter().zip(&theirs).filter(|(_, e)| e.is_none())
            .filter_map(|(s, _)| hunt.interpret(&compile(s).ok()?, 300_000).map(|end| (s.clone(), end))).collect();
        ran.retain(|(_, (_, end))| *end != End::GaveUp);
        let list: Vec<String> = ran.iter().map(|s| s.0.clone()).collect();
        let mut differ = 0;
        for ((src, ours), theirs) in ran.iter().zip(hunt.runs(&list, &dir)) {
            if theirs.1 != End::GaveUp && (ours.0 != theirs.0 || !same_end(&squash(&ours.1), &squash(&theirs.1))) { differ += 1; hunt.note("differs", src) }
        }
        eprintln!("{} edited programs run, {wrong} wrongly accepted, {differ} behave differently; {} refused, {false_errors} wrongly", ran.len(), refused.len());
    }
    hunt.finish(&dir);
}
