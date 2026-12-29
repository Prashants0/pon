//! Random programs whose values say when they go away, compared with rustc: the same must be accepted, and
//! everything must go away at the same time. `PON_FUZZ_SEED` and `PON_FUZZ_ROUNDS` choose what to run;
//! `PON_SAVE` names a directory for the programs that were run.
mod common;
#[path = "common/kept.rs"]
mod kept;
use common::*;
use kept::Rng;
use std::fmt::Write;

const DECLS: &str = "\
use std::collections::BTreeMap; use std::rc::Rc;
struct D(i32); impl Drop for D { fn drop(&mut self) { println!(\"-{}\", self.0); } }
struct P { a: D, b: D }
struct Q { a: D, s: String } impl Drop for Q { fn drop(&mut self) { println!(\"-Q {}{}\", self.a.0, self.s); } }
enum E { A(D), B(D, i32), C } impl Drop for E { fn drop(&mut self) { let n = match self { E::A(d) => d.0, E::B(_, n) => *n, E::C => 0 }; println!(\"-E {n}\"); if n % 2 == 1 { *self = E::C; println!(\"-E.\"); } } }
enum F { A(D, D), B(P), C }
struct G<T>(T, i32); impl<T> Drop for G<T> { fn drop(&mut self) { println!(\"-G {}\", self.1); } }
struct R<'a>(&'a D, i32); impl Drop for R<'_> { fn drop(&mut self) { println!(\"-R {} {}\", self.0.0, self.1); } }
trait T { fn t(&self) -> i32; } impl T for D { fn t(&self) -> i32 { self.0 } } impl T for Q { fn t(&self) -> i32 { self.a.0 } }
fn d(n: i32) -> D { println!(\"+{n}\"); D(n) }
fn q(n: i32) -> Q { Q { a: d(n), s: n.to_string() } }
fn yes(n: i32) -> bool { println!(\"?{n}\"); n % 3 != 0 }
fn opt(n: i32) -> Option<D> { if n % 3 == 0 { None } else { Some(d(n)) } }
fn res(n: i32) -> Result<D, Q> { if n % 3 == 0 { Err(q(n)) } else { Ok(d(n)) } }
fn count(r: &Rc<D>) -> i32 { println!(\"c{}\", Rc::strong_count(r)); r.0 }
fn look(d: &D) -> i32 { println!(\"l{}\", d.0); d.0 }
fn same(d: D) -> D { println!(\"s{}\", d.0); d }
fn eat(d: D) -> i32 { println!(\"e{}\", d.0); d.0 }
fn two(a: D, b: i32, c: D) -> D { println!(\"t{b}\"); if b % 2 == 0 { return a; } c }
";
const TYPES: [&str; 20] = ["D", "D", "D", "P", "P", "Q", "E", "F", "(D, D)", "[D; 2]", "Option<D>", "Vec<D>", "Box<D>", "Rc<D>", "G<D>", "BTreeMap<i32, D>", "Box<dyn T>", "Box<[D]>", "Rc<[D]>", "Rc<dyn T>"];

#[derive(Clone)]
struct Var { name: String, ty: &'static str, mutable: bool, here: bool, loops: usize }

struct Gen { r: Rng, vars: Vec<Var>, names: i32, loops: usize, labels: Vec<(String, Option<&'static str>)>, ret: &'static str, left: i32, wild: bool }

impl Gen {
    fn n(&mut self) -> i32 { self.names += 1; self.names }
    fn name(&mut self) -> String { format!("v{}", self.n()) }
    fn ty(&mut self) -> &'static str { self.r.pick(&TYPES) }
    fn declare(&mut self, name: &str, ty: &'static str, mutable: bool) { self.vars.push(Var { name: name.into(), ty, mutable, here: true, loops: self.loops }) }

    /// A variable of that type that has its value, if there is one.
    fn var(&mut self, ty: &str, change: bool, moves: bool) -> Option<usize> {
        let ok = |v: &Var| v.ty == ty && (self.wild || v.here && (!change || v.mutable) && (!moves || v.loops == self.loops));
        let all: Vec<usize> = (0..self.vars.len()).filter(|i| ok(&self.vars[*i])).collect();
        if all.is_empty() { None } else { Some(all[self.r.below(all.len())]) }
    }
    /// What happens in only one of several ways, or perhaps never.
    fn maybe<R>(&mut self, f: impl FnOnce(&mut Self) -> R) -> R {
        let before = self.vars.clone();
        let r = f(self);
        self.vars.truncate(before.len());
        // What came back in one way is not there in the others.
        for (v, b) in self.vars.iter_mut().zip(&before) { v.here &= b.here }
        r
    }
    fn body(&mut self, value: Option<&'static str>) -> String {
        let n = self.vars.len();
        let mut s = String::from("{ ");
        for _ in 0..self.r.below(3) { s += &self.statement() }
        if let Some(t) = value { s += &self.value(t, 1) }
        self.vars.truncate(n);
        s + " }"
    }
    fn turn(&mut self, label: Option<(String, Option<&'static str>)>, f: impl FnOnce(&mut Self) -> String) -> String {
        self.loops += 1;
        let n = self.labels.len();
        self.labels.extend(label);
        let s = self.maybe(f);
        self.labels.truncate(n);
        self.loops -= 1;
        s
    }

    /// A number, made by looking at something.
    fn number(&mut self) -> String {
        if let Some(i) = self.var("D", false, false) && self.r.chance(35) { let v = &self.vars[i].name; return if self.r.chance(50) { format!("{v}.0") } else { format!("look(&{v})") } }
        if let Some(i) = self.var("Rc<D>", false, false) && self.r.chance(50) { return format!("count(&{})", self.vars[i].name) }
        match self.r.below(14) {
            0 => format!("{}.0", self.value("D", 1)),
            1 => format!("look(&{})", self.value("D", 1)),
            2 => format!("eat({})", self.value("D", 1)),
            3 => format!("{}.b.0", self.value("P", 1)),
            4 => format!("{}.a.0", self.value("Q", 1)),
            5 => format!("{}.len() as i32", self.value("Vec<D>", 1)),
            6 => format!("{}.0.0", self.value("G<D>", 1)),
            7 => format!("(match &{} {{ E::A(d) => d.0, E::B(d, n) => d.0 + n, E::C => 9 }})", self.value("E", 1)),
            8 => format!("{}.as_ref().map_or(3, |d| d.0)", self.value("Option<D>", 1)),
            9 => format!("{}.t()", self.value("Box<dyn T>", 1)),
            10 => format!("{}.len() as i32", self.value("Box<[D]>", 1)),
            11 => format!("{}.iter().map(|d| look(d)).sum::<i32>()", self.value("Rc<[D]>", 1)),
            12 => format!("{}.t()", self.value("Rc<dyn T>", 1)),
            _ => self.n().to_string(),
        }
    }

    fn value(&mut self, ty: &'static str, depth: usize) -> String {
        self.left -= 1;
        if self.r.chance(35) && let Some(i) = self.var(ty, false, true) { self.vars[i].here = false; return self.vars[i].name.clone() }
        if depth < 4 && self.left > 0 && self.r.chance(30) {
            let n = self.n();
            return match self.r.below(9) {
                0 => { let (a, b) = (self.maybe(|g| g.body(Some(ty))), self.maybe(|g| g.body(Some(ty)))); format!("(if yes({n}) {a} else {b})") }
                1 => { let v = self.value("Option<D>", depth + 1); let (a, b) = (self.maybe(|g| { g.declare("x", "D", false); g.body(Some(ty)) }), self.maybe(|g| g.body(Some(ty)))); format!("(match {v} {{ Some(x) => {a} None => {b} }})") }
                2 => { let a = self.turn(None, |g| { g.labels.clear(); g.body(Some(ty)) }); format!("(loop {{ break {a}; }})") }
                3 => { let l = format!("'b{n}"); let a = self.turn(Some((l.clone(), Some(ty))), |g| g.body(Some(ty))); format!("({l}: {a})") }
                4 => if let Some(i) = self.var(ty, true, false) { let v = self.vars[i].name.clone(); let new = self.value(ty, depth + 1); format!("std::mem::replace(&mut {v}, {new})") } else { format!("({})", self.body(Some(ty))) },
                5 => { let (v, k) = (self.value(ty, depth + 1), self.number()); format!("({v}, {k}).0") }
                6 => { let (k, v) = (self.number(), self.value(ty, depth + 1)); format!("({{ let k = {k}; println!(\"k{{k}}\"); {v} }})") }
                7 => { let v = self.value(ty, depth + 1); format!("(move || {v})()") }
                _ => format!("({})", self.body(Some(ty))),
            };
        }
        let n = self.n();
        match ty {
            "D" => match self.r.below(if depth < 4 { 14 } else { 2 }) {
                0..4 => format!("d({n})"),
                4 => format!("same({})", self.value("D", depth + 1)),
                5 => format!("{}.a", self.value("P", depth + 1)),
                6 => format!("{}.1", self.value("(D, D)", depth + 1)),
                7 => format!("(*{})", self.value("Box<D>", depth + 1)),
                8 => format!("{}.unwrap_or_else(|| d({n}))", self.value("Option<D>", depth + 1)),
                9 => format!("{}.pop().unwrap_or(d({n}))", self.value("Vec<D>", depth + 1)),
                10 => { let (a, b) = (self.value("D", depth + 1), self.value("D", depth + 1)); format!("two({a}, {n}, {b})") }
                12 => format!("{}.into_vec().pop().unwrap_or(d({n}))", self.value("Box<[D]>", depth + 1)),
                11 => format!("(match {} {{ F::A(_, x) => x, F::B(p) => p.b, F::C => d({n}) }})", self.value("F", depth + 1)),
                _ => match self.var("P", false, true) { Some(i) => { self.vars[i].here = false; format!("{}.{}", self.vars[i].name, self.r.pick(&["a", "b"])) } None => format!("D({n})") },
            },
            "P" => match self.r.below(3) { 0 => { let (a, b) = (self.value("D", depth + 1), self.value("D", depth + 1)); format!("P {{ b: {b}, a: {a} }}") } 1 => { let (a, b) = (self.value("D", depth + 1), self.value("P", depth + 1)); format!("P {{ a: {a}, ..{b} }}") } _ => format!("P {{ a: d({n}), b: D({n}) }}") },
            "Q" => if depth < 4 && self.r.chance(50) { format!("Q {{ a: {}, s: String::from(\"q\") }}", self.value("D", depth + 1)) } else { format!("q({n})") },
            "E" => match self.r.below(3) { 0 => format!("E::A({})", self.value("D", depth + 1)), 1 => format!("E::B(d({n}), {})", self.number()), _ => "E::C".into() },
            "F" => match self.r.below(3) { 0 => { let (a, b) = (self.value("D", depth + 1), self.value("D", depth + 1)); format!("F::A({a}, {b})") } 1 => format!("F::B({})", self.value("P", depth + 1)), _ => "F::C".into() },
            "(D, D)" => { let (a, b) = (self.value("D", depth + 1), self.value("D", depth + 1)); format!("({a}, {b})") }
            "[D; 2]" => { let (a, b) = (self.value("D", depth + 1), self.value("D", depth + 1)); format!("[{a}, {b}]") }
            "Option<D>" => match self.r.below(4) { 0 => format!("Some({})", self.value("D", depth + 1)), 1 => format!("res({n}).ok()"), 2 => "None::<D>".into(), _ => format!("opt({n})") },
            "Vec<D>" => match self.r.below(4) { 0 => { let (a, b) = (self.value("D", depth + 1), self.value("D", depth + 1)); format!("vec![{a}, {b}]") } 1 => format!("Vec::from({})", self.value("[D; 2]", depth + 1)), 2 => format!("{}.into_iter().collect::<Vec<D>>()", self.value("Option<D>", depth + 1)), _ => format!("(0..{}).map(|i| d({n} + i)).collect::<Vec<D>>()", self.r.below(4)) },
            "Box<D>" => format!("Box::new({})", self.value("D", depth + 1)),
            "Rc<D>" => match self.var("Rc<D>", false, false) { Some(i) => format!("Rc::clone(&{})", self.vars[i].name), None => format!("Rc::new({})", self.value("D", depth + 1)) },
            "Box<[D]>" => match self.r.below(4) { 0 => format!("{}.into_boxed_slice()", self.value("Vec<D>", depth + 1)), 1 => format!("(Box::new({}) as Box<[D]>)", self.value("[D; 2]", depth + 1)), 2 => format!("{}.into_iter().collect::<Box<[D]>>()", self.value("Vec<D>", depth + 1)), _ => format!("Box::<[D]>::from({})", self.value("[D; 2]", depth + 1)) },
            "Rc<[D]>" => match self.var("Rc<[D]>", false, false) { Some(i) => format!("Rc::clone(&{})", self.vars[i].name), None if self.r.chance(50) => format!("Rc::<[D]>::from({})", self.value("Vec<D>", depth + 1)), None => format!("(Rc::new({}) as Rc<[D]>)", self.value("[D; 2]", depth + 1)) },
            "Rc<dyn T>" => match self.var("Rc<dyn T>", false, false) { Some(i) => format!("{}.clone()", self.vars[i].name), None if self.r.chance(50) => format!("(Rc::new({}) as Rc<dyn T>)", self.value("D", depth + 1)), None => format!("(Rc::new(q({n})) as Rc<dyn T>)") },
            "G<D>" => format!("G({}, {n})", self.value("D", depth + 1)),
            "BTreeMap<i32, D>" => { let (a, b) = (self.value("D", depth + 1), self.value("D", depth + 1)); format!("BTreeMap::from([({n}, {a}), ({}, {b})])", n + self.r.below(2) as i32) }
            _ => if self.r.chance(50) { format!("(Box::new({}) as Box<dyn T>)", self.value("D", depth + 1)) } else { format!("(Box::new(q({n})) as Box<dyn T>)") },
        }
    }

    fn statement(&mut self) -> String {
        if self.left <= 0 { return format!("println!(\"{}\"); ", self.n()) }
        self.left -= 1;
        let (t, n) = (self.ty(), self.n());
        match self.r.below(39) {
            0..6 => { let (v, x, m) = (self.value(t, 0), self.name(), self.r.chance(60)); self.declare(&x, t, m); format!("let {}{x}: {t} = {v}; ", if m { "mut " } else { "" }) }
            6 => format!("let _ = {}; ", self.value(t, 0)),
            7 => { let v = self.value(t, 0); format!("let _k{n} = {v}; ") }
            8 | 9 => format!("Some({}); ", self.value(t, 0)),
            10..13 => match self.var(t, true, false) { Some(i) => { let v = self.value(t, 0); self.vars[i].here = self.vars[i].loops == self.loops || self.vars[i].here; format!("{} = {v}; ", self.vars[i].name) } None => format!("println!(\"{{}}\", {}); ", self.number()) },
            13 => match self.var("P", true, false) { Some(i) => format!("{}.{} = {}; ", self.vars[i].name.clone(), self.r.pick(&["a", "b"]), self.value("D", 0)), None => String::new() },
            14 => match self.var(t, false, true) { Some(i) => { self.vars[i].here = false; format!("drop({}); ", self.vars[i].name) } None => format!("drop({}); ", self.value(t, 0)) },
            15 | 16 => { let k = self.number(); let a = self.maybe(|g| g.body(None)); if self.r.chance(50) { let b = self.maybe(|g| g.body(None)); format!("if yes({k}) {a} else {b} ") } else { format!("if yes({k}) {a} ") } }
            17 => { let l = format!("'l{n}"); let v = self.value("Vec<D>", 0); let a = self.turn(Some((l.clone(), None)), |g| { g.declare("x", "D", false); g.body(None) }); format!("{l}: for x in {v} {a} ") }
            18 => { let l = format!("'l{n}"); let a = self.turn(Some((l.clone(), None)), |g| g.body(None)); format!("{l}: for i in 0..3 {a} ") }
            19 => match self.var("Vec<D>", true, false) { Some(i) => { let v = self.vars[i].name.clone(); let a = self.turn(None, |g| { g.labels.clear(); g.declare("x", "D", false); g.body(None) }); format!("while let Some(x) = {v}.pop() {a} ") } None => String::new() },
            20 | 21 => match self.labels.last().cloned() {
                Some((l, None)) if self.r.chance(50) => { let k = self.number(); format!("if yes({k}) {{ {} {l}; }} ", self.r.pick(&["break", "continue"])) }
                Some((l, Some(t))) => { let v = self.maybe(|g| g.value(t, 1)); format!("if yes({n}) {{ break {l} {v}; }} ") }
                _ => { let t = self.ret; let v = self.maybe(|g| g.value(t, 1)); format!("if !yes({n}) {{ return {v}; }} ") }
            },
            22 => { let v = self.value("Option<D>", 0); let a = self.maybe(|g| { g.declare("x", "D", false); g.body(None) }); let b = self.maybe(|g| g.body(None)); format!("if let Some(x) = {v} {a} else {b} ") }
            23 => { let v = self.value("P", 0); let (a, b) = (self.name(), self.name()); self.declare(&a, "D", false); match self.r.below(3) { 0 => format!("let P {{ a: {a}, .. }} = {v}; "), 1 => { self.declare(&b, "D", false); format!("let P {{ b: {b}, a: {a} }} = {v}; ") } _ => format!("let P {{ b: {a}, a: _ }} = {v}; ") } }
            24 => { let (v, x) = (self.value("Option<D>", 0), self.name()); let t = self.ret; let r = self.maybe(|g| g.value(t, 1)); self.declare(&x, "D", false); format!("let Some({x}) = {v} else {{ return {r}; }}; ") }
            25 => { let v = self.value("D", 0); format!("let r{n} = &{v}; println!(\"r{{}}\", r{n}.0); ") }
            26 => { let v = self.value("F", 0); let a = self.maybe(|g| { g.declare("x", "D", false); g.body(None) }); let b = self.maybe(|g| { g.declare("p", "P", true); g.body(None) }); format!("match {v} {{ F::A(x, _) if yes({n}) => {a} F::B(mut p) => {b} _ => {{}} }} ") }
            27 => match self.var("D", false, false) { Some(i) => format!("let r{n} = R(&{}, {n}); ", self.vars[i].name), None => String::new() },
            28 => match self.var("Vec<D>", true, false) { Some(i) => { let v = self.vars[i].name.clone(); let x = self.value("D", 0); self.r.pick(&["V.push(X); ", "V.insert(0, X); ", "V.truncate(1); ", "V.retain(|d| yes(d.0)); ", "V.extend(Some(X)); ", "V.clear(); ", "V.drain(..V.len() / 2); "]).replace('V', &v).replace('X', &x) } None => String::new() },
            29 => match self.var("BTreeMap<i32, D>", true, false) { Some(i) => { let v = self.vars[i].name.clone(); let x = self.value("D", 0); self.r.pick(&["V.insert(N, X); ", "V.remove(&N); ", "V.pop_first(); "]).replace('V', &v).replace('X', &x).replace('N', &(n / 2).to_string()) } None => String::new() },
            30 => { let x = self.name(); let (a, b) = (self.maybe(|g| g.value(t, 1)), self.maybe(|g| g.value(t, 1))); self.declare(&x, t, false); format!("let {x}: {t}; if yes({n}) {{ {x} = {a}; }} else {{ println!(\"o\"); {x} = {b}; }} ") }
            31 | 32 => {
                let t = if self.r.chance(40) { "Rc<D>" } else { t };
                match self.var(t, false, true) { Some(i) => { let gone = self.r.chance(70); self.vars[i].here &= !gone; format!("{}{}; ", if gone { "" } else { "let _ = " }, self.vars[i].name) } None => String::new() }
            }
            33 => match self.var("P", false, true) { Some(i) => { self.vars[i].here = false; format!("{}{}.a; ", self.r.pick(&["", "let _ = "]), self.vars[i].name) } None => String::new() },
            34 | 35 => { let v = self.value(t, 1); let l = format!("'c{n}"); match self.r.below(4) { 0 => format!("{{ {v} }}; "), 1 => format!("{l}: {{ break {l} {v}; }}; "), 2 => format!("({v}); "), _ => format!("match {n} {{ _ => {v} }}; ") } }
            36 => { let k = self.number(); let t = self.ret; let r = self.maybe(|g| g.value(t, 1)); let more = self.number(); format!("let 0..={n} = {k} else {{ let e = {more}; println!(\"e{{e}}\"); return {r}; }}; ") }
            37 => match self.var("Rc<D>", false, false) { Some(i) => format!("count(&{}); ", self.vars[i].name), None => String::new() },
            _ => self.body(None) + " ",
        }
    }
    fn program(mut self) -> String {
        self.ret = self.ty();
        let ret = self.ret;
        let mut s = format!("{DECLS}fn f(p0: D, mut p1: {ret}, p2: P) -> {ret} {{ ");
        for (name, t) in [("p0", "D"), ("p1", ret), ("p2", "P")] { self.declare(name, t, name == "p1") }
        for _ in 0..3 + self.r.below(6) { s += &self.statement(); if self.r.chance(30) { s.push('\n') } }
        s += &self.value(ret, 1);
        self.vars.clear();
        let _ = write!(s, " }}\nfn main() {{ let r = f(d(901), {}, P {{ a: d(902), b: d(903) }}); println!(\"end\"); }}\n", self.value(ret, 3));
        s
    }
}

#[test]
fn everything_goes_away_when_rustc_says() {
    if !have_rustc() { return }
    let var = |n: &str| std::env::var(n).ok().and_then(|s| s.parse().ok());
    let (seed, rounds) = (var("PON_FUZZ_SEED").unwrap_or(1), var("PON_FUZZ_ROUNDS").unwrap_or(1));
    let (mut both, mut neither, mut wrong, mut refused, mut saved) = (0, 0, 0, 0, 0);
    for round in 0..rounds {
        let mut r = Rng(seed + round);
        let programs: Vec<String> = (0..200).map(|i| Gen { r: Rng(r.next()), vars: vec![], names: 0, loops: 0, labels: vec![], ret: "", left: 12 + i % 30, wild: i % 5 == 0 }.program()).collect();
        let dir = temp_dir(&format!("drops{seed}"));
        let (mut srcs, mut ours) = (vec![], vec![]);
        for (src, theirs) in programs.iter().zip(rustc_rejects(&programs, &dir)) {
            let body = &src[DECLS.len()..];
            match (compile(src), theirs) {
                (Ok(p), None) => {
                    both += 1;
                    let Ok(end) = std::panic::catch_unwind(|| run_all(&p, "main", 1_000_000)) else { wrong += 1; eprintln!("== BROKEN\n{body}"); continue };
                    if end.2 != End::GaveUp { srcs.push(src.clone()); ours.push(end) }
                }
                (Ok(_), Some(e)) => { wrong += 1; eprintln!("== accepted, but rustc says {e}\n{body}") }
                (Err(_), Some(_)) => neither += 1,
                (Err(d), None) => {
                    if d[0].code == "unsupported" { refused += 1 } else { wrong += 1 }
                    eprintln!("== only here {}: {} `{}`\n{body}", d[0].code, d[0].message, &src[d[0].start as usize..d[0].end as usize]);
                }
            }
        }
        for ((src, a), b) in srcs.iter().zip(&ours).zip(rustc_run_all(&srcs, &dir)) {
            if a.0 != b.0 || !same_end(&a.2, &b.1) { wrong += 1; eprintln!("== differs: {:?} {:?}\n   rustc: {:?} {:?}\n{}", a.0, a.2, b.0, b.1, &src[DECLS.len()..]) }
            if let Ok(to) = std::env::var("PON_SAVE") { std::fs::write(format!("{to}/d{saved}.pon"), src).unwrap(); saved += 1 }
        }
    }
    eprintln!("seed {seed}: {both} accepted by both, {neither} by neither, {refused} only by rustc, {wrong} wrong");
    assert!(wrong == 0 && both > 80 * rounds && refused * 20 < both);
}
