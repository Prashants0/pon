//! Random functions that keep, pass on, change and return references. They are of the
//! right types, but whether they borrow rightly is left to chance. Each is on a line of its
//! own, so that errors can be told apart. `crates/tovi` uses this too.

#[derive(Clone)]
pub struct Rng(pub u64);
impl Rng {
    pub fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ z >> 30).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ z >> 27).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ z >> 31
    }
    pub fn below(&mut self, n: usize) -> usize { (self.next() % n as u64) as usize }
    pub fn chance(&mut self, percent: usize) -> bool { self.below(100) < percent }
    pub fn pick<T: Copy>(&mut self, s: &[T]) -> T { s[self.below(s.len())] }
}

/// What the functions call.
pub const PRELUDE: &str = "\
#[derive(Clone, Debug, PartialEq)] struct P { a: String, n: i32, v: Vec<i32> }
impl P {
fn name(&self) -> &str { &self.a }
fn text(&self) -> &String { &self.a }
fn text_mut(&mut self) -> &mut String { &mut self.a }
fn num(&self) -> &i32 { &self.n }
fn num_mut(&mut self) -> &mut i32 { &mut self.n }
fn list(&self) -> &Vec<i32> { &self.v }
fn list_mut(&mut self) -> &mut Vec<i32> { &mut self.v }
fn part(&self) -> &[i32] { &self.v[1..] }
fn me(&self) -> &P { self }
fn me_mut(&mut self) -> &mut P { self.n += 1; self }
fn with<'a>(&self, o: &'a str) -> &'a str { if self.n > 1 { o.trim() } else { \"none\" } }
fn or<'a>(&'a self, o: &str) -> &'a str { if o.len() > 2 { self.a.as_str() } else { \"or\" } }
fn both<'a>(&'a self, o: &'a P) -> &'a P { if self.n > o.n { self } else { o } }
fn size(&self) -> usize { self.a.len() + self.v.len() }
fn grow(&mut self, s: &str) { self.a.push_str(s); self.v.push(self.n); self.n += 1; }
}
#[derive(Clone, Copy, Debug, PartialEq)] struct Q { x: i32, a: [i32; 3] }
impl Q { fn x_mut(&mut self) -> &mut i32 { &mut self.x } fn all(&self) -> &[i32] { &self.a } fn arr(&mut self) -> &mut [i32; 3] { &mut self.a } }
fn mkq() -> Q { Q { x: 5, a: [3, 8, 1] } }
fn either<'a>(a: &'a mut Q, b: &'a mut Q) -> &'a mut Q { if a.x > b.x { a } else { b.x += 1; b } }
#[derive(Clone, Copy, Debug, PartialEq)] struct H<'a> { s: &'a str, r: &'a i32 }
impl<'a> H<'a> {
fn new(s: &'a str, r: &'a i32) -> H<'a> { H { s, r } }
fn text(&self) -> &'a str { self.s }
fn near(&self) -> &str { self.s.trim() }
fn num(&self) -> &'a i32 { self.r }
fn set(&mut self, s: &'a str) { self.s = s; }
fn or(self, o: H<'a>) -> H<'a> { if *self.r > *o.r { self } else { H { s: self.s, r: o.r } } }
}
#[derive(Debug)] struct M<'a> { v: &'a mut Vec<i32>, n: i32 }
impl<'a> M<'a> {
fn list(&mut self) -> &mut Vec<i32> { self.n += 1; self.v }
fn look(&self) -> &Vec<i32> { self.v }
fn end(self) -> &'a mut Vec<i32> { self.v }
fn add(&mut self, i: i32) { self.v.push(i + self.n); }
}
fn mkk() -> Vec<&'static str> { vec![\"kk\", \" l\"] }
fn add_k<'a>(k: &mut Vec<&'a str>, s: &'a str) { k.push(s); }
fn mix<'a>(k: &mut Vec<&'a str>, o: &Vec<&'a str>) { let s = o[0]; k.push(s); }
fn first<'a>(k: &[&'a str]) -> &'a str { k[0] }
fn first_in<'a>(k: &'a [&str]) -> &'a str { k[0] }
fn some<'a>(s: &'a str, r: &'a i32) -> Option<&'a i32> { if s.len() > 2 { Some(r) } else { None } }
fn mk() -> String { String::from(\" ab c\") }
fn mkv() -> Vec<i32> { vec![4, 2, 7] }
fn mkw() -> Vec<String> { vec![mk(), \"dé, f\".to_string()] }
fn mkp() -> P { P { a: \"pq r\".to_string(), n: 3, v: mkv() } }
fn eat_s(s: String) -> i32 { s.len() as i32 }
fn eat_v(v: Vec<i32>) -> i32 { v.len() as i32 }
fn eat_w(w: Vec<String>) -> i32 { w.len() as i32 }
fn eat_p(p: P) -> i32 { p.n }
fn longest<'a>(a: &'a str, b: &'a str) -> &'a str { if a.len() >= b.len() { a } else { b } }
fn left<'a>(a: &'a str, b: &str) -> &'a str { if b.len() > 3 { a } else { a.trim() } }
fn word(s: &str) -> &str { for w in s.split(' ') { if w.len() > 1 { return w; } } \"\" }
fn fixed(s: &'static str) -> &'static str { s }
fn least(v: &[i32]) -> &i32 { let mut b = &v[0]; for x in v { if *x < *b { b = x; } } b }
fn or_i<'a>(a: &'a i32, b: &'a i32) -> &'a i32 { if *a > *b { a } else { b } }
fn left_i<'a, 'b>(a: &'a i32, b: &'b i32) -> &'a i32 { print!(\"{b} \"); a }
fn or_mi<'a>(a: &'a mut i32, b: &'a mut i32) -> &'a mut i32 { if *a > *b { a } else { b } }
fn bump(r: &mut i32) -> &mut i32 { *r += 1; r }
fn cell(v: &mut [i32], i: usize) -> &mut i32 { &mut v[i] }
fn rest(v: &[i32]) -> &[i32] { if v.len() > 1 { &v[1..] } else { v } }
fn rest_mut(v: &mut [i32]) -> &mut [i32] { &mut v[1..] }
fn one(w: &[String], i: usize) -> &String { &w[i] }
fn one_mut(w: &mut Vec<String>, i: usize) -> &mut String { &mut w[i] }
fn add(s: &mut String, t: &str) -> usize { s.push_str(t); s.len() }
fn put(v: &mut Vec<i32>, x: &i32) { v.push(*x); }
fn fill(v: &mut [i32], x: i32) { for y in v.iter_mut() { *y += x; } }
fn swap(a: &mut i32, b: &mut i32) { let t = *a; *a = *b; *b = t; }
fn deep_i(r: &mut i32, n: i32) -> &mut i32 { if n > 0 { let q = deep_i(r, n - 1); *q += n; return q; } r }
fn deep_r<'a>(a: &'a i32, b: &'a i32, n: i32) -> &'a i32 { if n > 0 { let q = deep_r(b, a, n - 1); if *q > n { return q; } } a }
fn deep_v(v: &mut Vec<i32>, n: i32) -> &mut Vec<i32> { if n > 0 { let q = deep_v(v, n - 1); q.push(n); return q; } v }
fn deep_p(p: &mut P, n: i32) -> &mut P { if n > 0 { let q = deep_p(p, n - 1); q.n += n; return q; } p }
fn deep_t(s: &str, n: i32) -> &str { if n > 0 { let q = deep_t(s, n - 1); if q.len() > 2 { return q.trim(); } } s }
";

// The last ones call themselves so that they are not inlined.

/// Types of values, and what references can refer to beyond these.
const I: u8 = 0; const S: u8 = 1; const V: u8 = 2; const W: u8 = 3; const P: u8 = 4; const STR: u8 = 5; const SL: u8 = 6; const A: u8 = 7; const Q: u8 = 8;
/// These have references in them.
const H: u8 = 9; const K: u8 = 10; const O: u8 = 11; const M: u8 = 12;
const NAMES: [&str; 13] = ["i32", "String", "Vec<i32>", "Vec<String>", "P", "str", "[i32]", "[i32; 3]", "Q", "H<'_>", "Vec<&str>", "Option<&i32>", "M<'_>"];
const MAKE: [&str; 13] = ["2", "mk()", "mkv()", "mkw()", "mkp()", "mk()", "mkv()", "[6, 1, 4]", "mkq()", "H { s: \"h j\", r: &4 }", "mkk()", "Some(&8)", "M { v: &mut mkv(), n: 1 }"];
const OWN: [u8; 14] = [I, S, V, W, P, A, Q, I, S, V, H, K, O, M];
#[derive(Clone, Copy, PartialEq)]
enum By { Value, Ref, Mut }
type Ty = (By, u8);
fn show(t: Ty) -> String { format!("{}{}", match t.0 { By::Value => "", By::Ref => "&", By::Mut => "&mut " }, NAMES[t.1 as usize]) }

#[derive(Clone)]
struct Var { name: String, ty: Ty, mutable: bool }

struct Gen<'r> { r: &'r mut Rng, vars: Vec<Var>, names: usize, loops: Vec<Option<Ty>>, ret: Option<Ty>, budget: i32 }

/// A function named `f{n}` on one line, and one named `r{n}` on the next that calls it.
pub fn function(r: &mut Rng, n: usize) -> String {
    let mut g = Gen { r, vars: vec![], names: 0, loops: vec![], ret: None, budget: 0 };
    g.function(n)
}

impl Gen<'_> {
    /// The variables that can be named, with a place of type `t` in each: the text of the
    /// place, whether it can be changed, and whether all of it is a variable.
    fn places(&mut self, t: u8) -> Vec<(String, bool, bool)> {
        let mut out = vec![];
        // Now and then an index that is computed.
        let by = if t != A && self.r.chance(12) { self.place(I, false).map(|p| format!("{} as usize % 2", paren(p.0))) } else { None };
        // Rarely one that also gives a variable another value.
        let set: Vec<Var> = if self.r.chance(3) { self.vars.iter().filter(|v| v.mutable && v.ty.1 != I).cloned().collect() } else { vec![] };
        let by = if set.is_empty() { by } else {
            let v = &set[self.r.below(set.len())];
            Some(format!("{{ {} = {}; {} }}", v.name, self.want(v.ty, 0), self.r.below(2)))
        };
        let at = |i: usize| by.clone().unwrap_or(i.to_string());
        for (i, v) in self.vars.iter().enumerate() {
            if self.vars[i + 1..].iter().any(|w| w.name == v.name) { continue }
            let (name, (by, of)) = (&v.name, v.ty);
            let writable = match by { By::Value => v.mutable, By::Ref => false, By::Mut => true };
            if of == t { out.push((if by == By::Value { name.clone() } else { format!("*{name}") }, writable, by == By::Value)) }
            match (of, t) {
                (P, S) => out.push((format!("{name}.a"), writable, false)),
                (P, I) => out.push((format!("{name}.n"), writable, false)),
                (P, V) => out.push((format!("{name}.v"), writable, false)),
                (W, S) => for i in 0..2 { out.push((format!("{name}[{}]", at(i)), writable, false)) },
                (Q, I) => { out.push((format!("{name}.x"), writable, false)); out.push((format!("{name}.a[{}]", at(i % 3)), writable, false)) }
                (Q, A) => out.push((format!("{name}.a"), writable, false)),
                (M, V) => out.push((format!("*{name}.v"), writable, false)),
                (M, I) => out.push((format!("{name}.v[{}]", at(i % 2)), writable, false)),
                (V | SL | A, I) => out.push((format!("{name}[{}]", at(i % 2)), writable, false)),
                _ => {}
            }
        }
        out
    }
    fn place(&mut self, t: u8, change: bool) -> Option<(String, bool, bool)> {
        let mut all = self.places(t);
        if change && self.r.chance(95) { all.retain(|p| p.1) }
        if all.is_empty() { None } else { let i = self.r.below(all.len()); Some(all.swap_remove(i)) }
    }
    fn var(&mut self, t: Ty) -> Option<String> {
        let all: Vec<&Var> = self.vars.iter().enumerate().filter(|(i, v)| v.ty == t && !self.vars[i + 1..].iter().any(|w| w.name == v.name)).map(|v| v.1).collect();
        if all.is_empty() { None } else { Some(all[self.r.below(all.len())].name.clone()) }
    }

    /// Something in a value with references that is of type `t`.
    fn held(&mut self, t: Ty) -> Option<String> {
        let mut all: Vec<(String, u8)> = vec![];
        for of in [H, K, O, M] { all.extend(self.places(of).into_iter().map(|p| (p.0.trim_start_matches('*').to_string(), of))) }
        let ways: Vec<String> = all.into_iter().flat_map(|(n, of)| match (of, t) {
            (H, (By::Ref, STR)) => vec![format!("{n}.s"), format!("{n}.text()"), format!("{n}.near()"), format!("{n}.s.trim()")],
            (H, (By::Ref, I)) => vec![format!("{n}.r"), format!("{n}.num()")],
            (K, (By::Ref, STR)) => vec![format!("{n}[0]"), format!("{n}[1].trim()"), format!("first(&{n})"), format!("first_in(&{n})")],
            (O, (By::Ref, I)) => vec![format!("{n}.unwrap_or(&7)"), format!("if let Some(q) = {n} {{ q }} else {{ &3 }}"), format!("match &{n} {{ Some(q) => q, None => &3 }}")],
            (M, (By::Mut, V)) => vec![format!("{n}.v"), format!("{n}.list()"), format!("{n}.end()"), format!("&mut *{n}.v")],
            (M, (By::Ref, V)) => vec![format!("&*{n}.v"), format!("{n}.look()"), format!("{n}.v")],
            _ => vec![],
        }).collect();
        if ways.is_empty() { None } else { Some(ways[self.r.below(ways.len())].clone()) }
    }

    /// A value that is not a reference.
    fn own(&mut self, t: u8) -> String {
        if self.r.chance(35) && let Some(p) = self.place(t, false) {
            return if t == I || t == M || t >= A { p.0 } else if self.r.chance(40) && p.2 { p.0 } else { format!("{}.clone()", p.0.trim_start_matches('*')) };
        }
        match (t, self.r.below(4)) {
            (I, 0) => { let s = self.want((By::Ref, STR), 0); format!("{}.len() as i32", paren(s)) }
            (I, 1) => { let s = self.want((By::Ref, I), 0); format!("*{}", paren(s)) }
            (I, _) => self.r.below(9).to_string(),
            (S, 0) => { let s = self.want((By::Ref, STR), 0); format!("{}.to_string()", paren(s)) }
            (S, 1) => format!("String::from(\"{}\")", self.r.pick(&["xy z", " k", "é"])),
            (S, _) => "mk()".into(),
            (V, 0) => format!("vec![{}, 5]", self.r.below(9)),
            (V, _) => "mkv()".into(),
            (H, k) => {
                let (s, r) = (self.want((By::Ref, STR), 1), self.want((By::Ref, I), 0));
                match k {
                    0 => format!("H::new({s}, {r})"),
                    1 => { let h = self.own(H); format!("H::new({s}, {r}).or({h})") }
                    2 => format!("H {{ s: {s}, ..{} }}", self.place(H, false).map_or(MAKE[H as usize].into(), |p| p.0)),
                    _ => format!("H {{ s: {s}, r: {r} }}"),
                }
            }
            (K, 0 | 1) => { let (a, b) = (self.want((By::Ref, STR), 1), self.want((By::Ref, STR), 0)); format!("vec![{a}, {b}]") }
            (K, 2) => match self.place(K, false) { Some(p) => format!("{}.clone()", p.0.trim_start_matches('*')), None => "mkk()".into() },
            (O, 0..=2) => { let r = self.want((By::Ref, I), 1); format!("Some({r})") }
            (O, _) => { let (s, r) = (self.want((By::Ref, STR), 0), self.want((By::Ref, I), 0)); format!("some({s}, {r})") }
            (M, _) => { let v = self.want((By::Mut, V), 0); format!("M {{ v: {v}, n: 3 }}") }
            (A, 0) => { let i = self.own(I); format!("[{i}, 2, 9]") }
            _ => MAKE[t as usize].into(),
        }
    }

    /// A reference of type `t`, where it is known that one is wanted.
    fn want(&mut self, t: Ty, d: usize) -> String {
        if self.r.chance(30) {
            // What turns into the type by itself.
            let of = match t.1 { STR => S, SL if self.r.chance(50) => A, SL => V, o => o };
            if t.0 == By::Ref && self.r.chance(20) && let Some(v) = self.var((By::Mut, of)) { return v }
            if t.0 == By::Ref && of != t.1 && self.r.chance(40) && let Some(v) = self.var((By::Ref, of)) { return v }
            if let Some(p) = self.place(of, t.0 == By::Mut) { return format!("{}{}", if t.0 == By::Mut { "&mut " } else { "&" }, p.0) }
        }
        self.refer(t, d)
    }

    /// An expression whose type is `t` by itself.
    fn refer(&mut self, t: Ty, d: usize) -> String {
        let (by, of) = t;
        let sign = if by == By::Mut { "&mut " } else { "&" };
        let short = d == 0 || self.budget <= 0;
        if self.r.chance(35) && let Some(e) = self.held(t) { return e }
        if self.r.chance(30) && let Some(v) = self.var(t) { return v }
        if !short && self.r.chance(22) {
            let d = d - 1;
            return match self.r.below(5) {
                0 | 1 => {
                    let (c, a) = (self.condition(), self.refer(t, d));
                    let b = self.refer(t, d);
                    format!("if {c} {{ {a} }} else {{ {b} }}")
                }
                2 => {
                    let n = self.vars.len();
                    let mut s = String::from("{ ");
                    for _ in 0..1 + self.r.below(2) { s += &self.statement(d); s.push(' ') }
                    s += &self.refer(t, d);
                    self.vars.truncate(n);
                    s + " }"
                }
                3 => {
                    self.loops.push(Some(t));
                    let n = self.vars.len();
                    let s = self.statement(d);
                    let (c, a) = (self.condition(), self.refer(t, d));
                    let b = self.refer(t, d);
                    self.vars.truncate(n);
                    self.loops.pop();
                    format!("loop {{ {s} if {c} {{ break {a}; }} break {b}; }}")
                }
                _ => { let v = self.own(if of == STR { S } else if of == SL { V } else { of }); if of < STR || of >= A { format!("{sign}{}", paren(v)) } else { self.refer(t, 0) } }
            };
        }
        if (of < STR || of >= A) && self.r.chance(55) && let Some(p) = self.place(of, by == By::Mut) { return format!("{sign}{}", p.0) }
        let deep = d.saturating_sub(1);
        let k = self.r.below(6);
        match (by, of) {
            (By::Ref, STR) => match k {
                0 => format!("\"{}\"", self.r.pick(&["lit", " x y ", "wörd"])),
                1 => { let (a, b) = (self.want(t, deep), self.want(t, 0)); format!("{}({a}, {b})", self.r.pick(&["longest", "left"])) }
                2 => { let a = self.want(t, deep); if self.r.chance(60) { format!("word({a})") } else { format!("deep_t({a}, 2)") } }
                3 if let Some(p) = self.any_p(By::Ref) => match self.r.below(3) {
                    0 => format!("{p}.name()"),
                    1 => { let a = self.want(t, 0); format!("{p}.with({a})") }
                    _ => { let a = self.want(t, 0); format!("{p}.or({a})") }
                },
                4 if let Some(v) = self.var(t) => match self.r.below(3) { 0 => format!("{v}.trim()"), 1 => format!("&{v}[1..]"), _ => v },
                _ => match self.place(S, false) {
                    Some(p) => { let p = p.0.trim_start_matches('*').to_string(); match self.r.below(4) { 0 => format!("{p}.as_str()"), 1 => format!("&{p}[1..]"), 2 => format!("{p}.trim_end()"), _ => format!("{p}.trim()") } }
                    None => "fixed(\"st\")".into(),
                },
            },
            (By::Ref, I) => match k {
                0 | 1 => { let v = self.want((By::Ref, SL), deep); format!("least({v})") }
                2 => { let (a, b) = (self.want(t, deep), self.want(t, 0)); if self.r.chance(30) { format!("deep_r({a}, {b}, 3)") } else { format!("{}({a}, {b})", self.r.pick(&["or_i", "left_i"])) } }
                3 if let Some(p) = self.any_p(By::Ref) => format!("{p}.num()"),
                _ => format!("&{}", self.r.below(9)),
            },
            (By::Mut, I) => match k {
                0 => { let v = self.want((By::Mut, SL), deep); format!("cell({v}, {})", self.r.below(2)) }
                1 => { let (a, b) = (self.want(t, deep), self.want(t, 0)); format!("or_mi({a}, {b})") }
                2 => { let a = self.want(t, deep); if self.r.chance(50) { format!("bump({a})") } else { format!("deep_i({a}, 2)") } }
                3 if let Some(p) = self.any_p(By::Mut) => format!("{p}.num_mut()"),
                4 if let Some(p) = self.place(Q, true) => format!("{}.x_mut()", p.0.trim_start_matches('*')),
                _ => format!("&mut {}", self.r.below(9)),
            },
            (By::Ref | By::Mut, SL) if k == 5 && let Some(p) = self.place(A, by == By::Mut) => format!("{sign}{}[{}]", p.0.trim_start_matches('*'), self.r.pick(&["1..", "..2", ".."])),
            (By::Ref, SL) if k == 4 && let Some(p) = self.place(Q, false) => format!("{}.all()", p.0.trim_start_matches('*')),
            (By::Mut, A) if k < 3 && let Some(p) = self.place(Q, true) => format!("{}.arr()", p.0.trim_start_matches('*')),
            (By::Mut, Q) if k < 3 && d > 0 => { let (a, b) = (self.want(t, deep), self.want(t, 0)); format!("either({a}, {b})") }
            (By::Ref, SL) => match (k, self.place(V, false)) {
                (0, _) => { let v = self.want(t, deep); format!("rest({v})") }
                (1, _) if let Some(p) = self.any_p(By::Ref) => format!("{p}.part()"),
                (_, Some(p)) => format!("&{}[{}]", p.0.trim_start_matches('*'), self.r.pick(&["1..", "..2", ".."])),
                _ => "&[1, 2, 3]".into(),
            },
            (By::Mut, SL) => match (k, self.place(V, true)) {
                (0, _) => { let v = self.want(t, deep); format!("rest_mut({v})") }
                (_, Some(p)) => format!("&mut {}[{}]", p.0.trim_start_matches('*'), self.r.pick(&["1..", "..2", ".."])),
                _ => "&mut mkv()[..]".into(),
            },
            (By::Ref, S) => match k {
                0 | 1 => { let (w, i) = (self.want((By::Ref, W), deep), self.r.below(2)); format!("one({w}, {i})") }
                2 | 3 if let Some(p) = self.any_p(By::Ref) => format!("{p}.text()"),
                _ => "&mk()".into(),
            },
            (By::Mut, S) => match k {
                0 | 1 => { let (w, i) = (self.want((By::Mut, W), deep), self.r.below(2)); format!("one_mut({w}, {i})") }
                2 | 3 if let Some(p) = self.any_p(By::Mut) => format!("{p}.text_mut()"),
                _ => "&mut mk()".into(),
            },
            (By::Ref, V) if k < 3 && let Some(p) = self.any_p(By::Ref) => format!("{p}.list()"),
            (By::Mut, V) if k < 3 && let Some(p) = self.any_p(By::Mut) => format!("{p}.list_mut()"),
            (By::Mut, V) if k == 4 && d > 0 => { let v = self.want(t, deep); format!("deep_v({v}, 2)") }
            (By::Mut, P) if k == 4 && d > 0 => { let p = self.want(t, deep); format!("deep_p({p}, 2)") }
            (By::Ref, P) if k < 3 && let Some(p) = self.any_p(By::Ref) => if self.r.chance(50) { format!("{p}.me()") } else { let q = self.want(t, 0); format!("{p}.both({q})") },
            (By::Mut, P) if k < 3 && let Some(p) = self.any_p(By::Mut) => format!("{p}.me_mut()"),
            _ => format!("{sign}{}", MAKE[of as usize]),
        }
    }
    /// A `P` to call a method of.
    fn any_p(&mut self, by: By) -> Option<String> {
        let p = self.place(P, by == By::Mut)?.0;
        let p = p.trim_start_matches('*').to_string();
        Some(if self.r.chance(8) { format!("{p}.{}()", if by == By::Mut { "me_mut" } else { "me" }) } else { p })
    }

    fn condition(&mut self) -> String {
        match self.r.below(5) {
            0 => "true".into(),
            1 | 2 => { let i = self.own(I); format!("{} > {}", paren(i), self.r.below(6)) }
            3 => { let (a, b) = (self.want((By::Ref, STR), 0), self.r.pick(&["ab", "lit"])); format!("{}.starts_with(\"{b}\")", paren(a)) }
            _ => "c".into(),
        }
    }

    fn name(&mut self) -> String {
        if self.r.chance(12) && !self.vars.is_empty() { let i = self.r.below(self.vars.len()); return self.vars[i].name.clone() }
        self.names += 1;
        format!("x{}", self.names)
    }
    fn ref_type(&mut self) -> Ty {
        let by = if self.r.chance(60) { By::Ref } else { By::Mut };
        (by, if by == By::Ref { self.r.pick(&[I, S, V, W, P, STR, STR, STR, SL, I, A, Q, H, K, O]) } else { self.r.pick(&[I, I, S, V, W, P, SL, A, Q, H, K, K, M]) })
    }
    /// Change a value that has references.
    fn change(&mut self) -> Option<String> {
        let t = self.r.pick(&[H, K, K, O, M]);
        let p = self.place(t, true)?.0.trim_start_matches('*').to_string();
        let s = self.want((By::Ref, STR), 1);
        Some(match (t, self.r.below(4)) {
            (H, 0) => format!("{p}.s = {s};"),
            (H, 1) => { let r = self.want((By::Ref, I), 1); format!("{p}.r = {r};") }
            (H, 2) => { let o = self.own(H); format!("{p} = {p}.or({o});") }
            (H, _) => format!("{p}.set({s});"),
            (K, 0) => format!("{p}.push({s});"),
            (K, 1) => format!("{p}[0] = {s};"),
            (K, 2) => { let o = self.place(K, false)?.0; format!("mix(&mut {p}, &{o});") }
            (K, _) => format!("add_k(&mut {p}, {s});"),
            (O, 0) => { let r = self.want((By::Ref, I), 1); format!("{p}.insert({r});") }
            (O, _) => { let r = self.want((By::Ref, I), 1); format!("if let Some(q) = &mut {p} {{ *q = {r}; }}") }
            (_, 0) => { let v = self.want((By::Mut, V), 0); format!("{p}.v = {v};") }
            (_, 1) => format!("{p}.v.push(4);"),
            (_, _) => format!("{p}.add(5);"),
        })
    }
    fn block(&mut self, d: usize) -> String {
        let n = self.vars.len();
        let mut s = String::new();
        for _ in 0..1 + self.r.below(3) { s += &self.statement(d); s.push(' ') }
        self.vars.truncate(n);
        s
    }

    fn statement(&mut self, d: usize) -> String {
        self.budget -= 1;
        let d = if self.budget <= 0 { 0 } else { d };
        match self.r.below(if d == 0 { 70 } else { 100 }) {
            0..14 => {
                // Keep a reference.
                let t = self.ref_type();
                let (typed, mutable) = (self.r.chance(30), self.r.chance(40));
                let e = if typed { self.want(t, d) } else { self.refer(t, d) };
                let name = self.name();
                self.vars.push(Var { name: name.clone(), ty: t, mutable });
                format!("let {}{name}{} = {e};", if mutable { "mut " } else { "" }, if typed { format!(": {}", show(t)) } else { String::new() })
            }
            14..20 => {
                let t = self.r.pick(&OWN);
                let (e, name, mutable) = (self.own(t), self.name(), self.r.chance(75));
                self.vars.push(Var { name: name.clone(), ty: (By::Value, t), mutable });
                format!("let {}{name} = {e};", if mutable { "mut " } else { "" })
            }
            20..23 => {
                // Later.
                let (t, name, mutable) = (self.ref_type(), self.name(), self.r.chance(50));
                let first = format!("let {}{name}: {};", if mutable { "mut " } else { "" }, show(t));
                let then = match self.r.below(10) {
                    0 => String::new(),
                    1..4 => { let (c, a) = (self.condition(), self.want(t, 0)); let b = self.want(t, 0); format!(" if {c} {{ {name} = {a}; }} else {{ {name} = {b}; }}") }
                    _ => format!(" {name} = {};", self.want(t, d)),
                };
                self.vars.push(Var { name, ty: t, mutable });
                first + &then
            }
            23..32 => {
                // Let a reference refer to something else.
                let refs: Vec<Var> = self.vars.iter().filter(|v| v.ty.0 != By::Value && (v.mutable || v.name.len() % 5 == 0)).cloned().collect();
                if refs.is_empty() { return self.look() }
                let v = refs[self.r.below(refs.len())].clone();
                let Some(at) = self.vars.iter().rposition(|w| w.name == v.name) else { return self.look() };
                let t = self.vars[at].ty;
                if t.0 == By::Value { return self.look() }
                let e = self.want(t, d);
                format!("{} = {e};", v.name)
            }
            32..42 => {
                // Change a value.
                let t = self.r.pick(&[I, I, S, V, W, P, A, Q]);
                let e = if t == I { self.own(I) } else { self.own(t) };
                let Some(p) = self.place(t, true) else { return self.look() };
                if t == I && self.r.chance(60) { format!("{} += 1;", p.0) } else { format!("{} = {e};", p.0) }
            }
            42..53 => {
                let t = self.r.pick(&[S, S, V, V, W, P]);
                let Some(p) = self.place(t, true) else { return self.look() };
                let p = p.0.trim_start_matches('*').to_string();
                match (t, self.r.below(3)) {
                    (S, 0) => { let s = self.want((By::Ref, STR), 0); format!("{p}.push_str({s});") }
                    (S, 1) => format!("{p}.push('!');"),
                    (S, _) => { let s = self.want((By::Ref, STR), 0); format!("println!(\"{{}}\", add(&mut {p}, {s}));") }
                    (V, 0) => { let i = self.own(I); format!("{p}.push({i});") }
                    (V, 1) => { let i = self.want((By::Ref, I), 0); format!("put(&mut {p}, {i});") }
                    (V, _) => { let i = self.own(I); format!("fill(&mut {p}, {i});") }
                    (W, _) => { let s = self.own(S); format!("{p}.push({s});") }
                    _ => { let s = self.want((By::Ref, STR), 0); format!("{p}.grow({s});") }
                }
            }
            53..55 => match self.change() { Some(s) => s, None => self.look() },
            55..56 => {
                let t = self.r.pick(&[S, V, W, P]);
                match self.place(t, false) { Some(p) if p.2 => format!("println!(\"{{}}\", eat_{}({}));", ["", "s", "v", "w", "p"][t as usize], p.0), _ => self.look() }
            }
            56..58 => { let (a, b) = (self.want((By::Mut, I), 0), self.want((By::Mut, I), 0)); format!("swap({a}, {b});") }
            58..70 => self.look(),
            70..78 => {
                let (c, a) = (self.condition(), self.block(d - 1));
                let leave = self.leave();
                if self.r.chance(50) { return format!("if {c} {{ {a}{leave} }}") }
                let b = self.block(d - 1);
                format!("if {c} {{ {a}{leave} }} else {{ {b} }}")
            }
            78..82 => format!("{{ {} }}", self.block(d - 1)),
            82..90 => {
                self.names += 1;
                let k = format!("k{}", self.names);
                self.loops.push(None);
                let (a, leave, b) = (self.block(d - 1), self.leave(), self.block(d - 1));
                self.loops.pop();
                let c = if leave.is_empty() { String::new() } else { format!("if {} {{ {leave} }} ", self.condition()) };
                format!("let mut {k} = 0; while {k} < 3 {{ {k} += 1; {a}{c}{b} }}")
            }
            _ => {
                let n = self.vars.len();
                let (name, k) = (self.name(), self.r.below(6));
                let (t, change) = match k { 0 | 1 => ((By::Ref, STR), false), 2 => ((By::Ref, I), false), 3 => ((By::Mut, I), true), 4 => ((By::Ref, S), false), _ => ((By::Mut, S), true) };
                let head = if k < 2 {
                    let s = self.want((By::Ref, STR), 0);
                    let s = paren(s);
                    if k == 0 { format!("{s}.split(' ')") } else { format!("{s}.split_whitespace()") }
                } else if self.r.chance(35) {
                    // A reference that the loop takes.
                    let list = if t.1 == I { self.r.pick(&[V, SL]) } else { W };
                    let e = self.want((t.0, list), 0);
                    paren(e)
                } else {
                    let Some(p) = self.place(if t.1 == I { V } else { W }, change) else { return self.look() };
                    let bare = p.0.trim_start_matches('*').to_string();
                    match (change, self.r.chance(50)) { (true, true) => format!("{bare}.iter_mut()"), (true, _) => format!("&mut {}", p.0), (_, true) => format!("{bare}.iter()"), _ => format!("&{}", p.0) }
                };
                self.vars.push(Var { name: name.clone(), ty: t, mutable: false });
                self.loops.push(None);
                let (a, leave) = (self.block(d - 1), self.leave());
                let c = if leave.is_empty() { String::new() } else { format!("if {} {{ {leave} }}", self.condition()) };
                self.loops.pop();
                self.vars.truncate(n);
                format!("for {name} in {head} {{ {a}{c} }}")
            }
        }
    }
    /// Leave a loop or the function, perhaps.
    fn leave(&mut self) -> String {
        match (self.r.below(5), self.loops.last().copied()) {
            (0, Some(None)) => "break;".into(),
            (1, Some(None)) => "continue;".into(),
            (0, Some(Some(t))) => format!("break {};", self.want(t, 0)),
            (2, _) => match self.ret { Some(t) => format!("return {};", self.want(t, 0)), None => "return;".into() },
            _ => String::new(),
        }
    }
    /// Use some variables.
    fn look(&mut self) -> String {
        let mut names: Vec<String> = vec![];
        for _ in 0..1 + self.r.below(2) {
            if self.vars.is_empty() { break }
            // References more often.
            let mut i = self.r.below(self.vars.len());
            if self.vars[i].ty.0 == By::Value { i = self.r.below(self.vars.len()) }
            names.push(self.vars[i].name.clone());
        }
        if names.is_empty() { names.push("c".into()) }
        format!("println!(\"{}\", {});", vec!["{:?}"; names.len()].join(" "), names.join(", "))
    }

    fn function(&mut self, n: usize) -> String {
        self.budget = 3 + self.r.below(10) as i32;
        let mut params = vec![];
        for i in 0..self.r.below(4) {
            let t = if self.r.chance(70) { self.ref_type() } else { (By::Value, self.r.pick(&OWN)) };
            let mutable = self.r.chance(40);
            params.push(Var { name: format!("a{i}"), ty: t, mutable });
        }
        // Which parameters a result is from.
        let lives = |t: Ty| (t.0 != By::Value) as usize + (t.1 >= H) as usize;
        let refs: Vec<usize> = (0..params.len()).filter(|&i| lives(params[i].ty) > 0).collect();
        let mut marks = vec![""; params.len()];
        let mut result = "";
        if !refs.is_empty() && self.r.chance(60) {
            // Mostly something that a parameter can give.
            let i = self.r.pick(&refs);
            self.ret = Some(if self.r.chance(60) { params[i].ty } else if self.r.chance(30) { (By::Value, self.r.pick(&[H, K, O, M])) } else { self.ref_type() });
            if params.iter().map(|p| lives(p.ty)).sum::<usize>() > 1 || self.r.chance(30) {
                result = "'a ";
                marks[i] = "'a ";
                for &j in &refs { if self.r.chance(40) { marks[j] = "'a " } else if self.r.chance(20) && j != i { marks[j] = "'b " } }
            }
        } else if refs.len() > 1 && self.r.chance(15) { for &j in &refs { marks[j] = "'a " } }
        // Of two lifetimes in a type, either or both can have the name.
        let typed = |t: Ty, mark: &str, which: usize| {
            let shown = show(t);
            let (outer, inner) = shown.split_at(match t.0 { By::Value => 0, By::Ref => 1, By::Mut => 5 });
            let (a, b) = if lives(t) < 2 { (mark, mark) } else { ([mark, "", mark][which], ["", mark, mark][which]) };
            let b = if t.1 < H || b.is_empty() { inner.to_string() } else { inner.replace("'_", b.trim()).replace('&', &format!("&{b}")) };
            outer.replace('&', &format!("&{a}")) + &b
        };
        let list: Vec<String> = params.iter().zip(&marks).map(|(v, m)| { let k = self.r.below(3); format!("{}{}: {}", if v.mutable { "mut " } else { "" }, v.name, typed(v.ty, m, k)) }).collect();
        self.vars = params.clone();
        let mut body = String::new();
        if self.r.chance(80) {
            for _ in 0..1 + self.r.below(2) {
                let (t, name) = (self.r.pick(&OWN), self.name());
                let mutable = self.r.chance(80);
                body += &format!("let {}{name} = {}; ", if mutable { "mut " } else { "" }, MAKE[t as usize]);
                self.vars.push(Var { name, ty: (By::Value, t), mutable });
            }
        }
        while self.budget > 0 { body += &self.statement(2); body.push(' ') }
        let ret = self.ret;
        let head = ret.map_or(String::new(), |t| format!(" -> {}", typed(t, result, 2)));
        if let Some(t) = ret {
            // Mostly from a parameter or a reference, as nothing else can be right.
            if self.r.chance(80) { self.vars.retain(|v| lives(v.ty) > 0) }
            body += &if t.0 == By::Value { self.own(t.1) } else { self.want(t, 1) };
            body.push(' ');
        } else if self.r.chance(60) { body += &self.look(); body.push(' ') }
        let names: Vec<&str> = [("'a ", "'a"), ("'b ", "'b")].iter().filter(|m| marks.contains(&m.0)).map(|m| m.1).collect();
        let generic = if names.is_empty() { String::new() } else { format!("<{}>", names.join(", ")) };
        let mut out = format!("fn f{n}{generic}({}c: bool){head} {{ {body}}}\n", list.iter().map(|p| format!("{p}, ")).collect::<String>());
        // Call it twice.
        out += &format!("fn r{n}() {{ ");
        for c in ["true", "false"] {
            let mut args = String::new();
            for (i, v) in params.iter().enumerate() {
                out += &format!("let mut o{i} = {}; ", MAKE[v.ty.1 as usize]);
                args += &format!("{}o{i}, ", match v.ty.0 { By::Value => "", By::Ref => "&", By::Mut => "&mut " });
            }
            let call = format!("f{n}({args}{c})");
            out += &if ret.is_some() { format!("let r = {call}; println!(\"{{r:?}}\"); ") } else { format!("{call}; ") };
            for (i, v) in params.iter().enumerate() { if v.ty.0 == By::Mut { out += &format!("println!(\"{{o{i}:?}}\"); ") } }
        }
        out + "}\n"
    }
}
fn paren(s: String) -> String { if s.contains(' ') || s.starts_with(['&', '*']) { format!("({s})") } else { s } }
