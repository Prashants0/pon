//! Random programs that move, borrow, change and free text, vectors and structs with
//! them, compared with rustc: the same must be accepted, do the same, and free all memory.
//! `PON_FUZZ_SEED` and `PON_FUZZ_ROUNDS` choose what to run.
mod common;
use common::*;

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

const DECLS: &str = "\
#[derive(Clone, Debug, PartialEq)] struct S { a: String, b: Vec<i32>, n: i32 }
#[derive(Clone, Debug, PartialEq)] struct T { s: S, v: Vec<S>, c: char, w: [String; 2] }
#[derive(Clone, Copy, Debug, PartialEq)] struct C { n: i32, t: &'static str }
fn mk(n: i32) -> S { S { a: format!(\"a{n}\"), b: vec![n; 2], n } }
fn mt(n: i32) -> T { T { s: mk(n), v: vec![mk(n + 1)], c: 'c', w: [n.to_string(), String::new()] } }
fn len(s: &str) -> usize { s.len() }
fn no() -> Vec<i32> { Vec::new() }
fn none() -> Vec<String> { Vec::new() }
fn sum(v: &[i32]) -> i32 { let mut t = 0; for x in v { t = x.wrapping_add(t); } t }
fn eat(s: String) -> i32 { s.len() as i32 }
fn eats(s: S) -> i32 { s.n }
fn eatv(v: Vec<i32>) -> i32 { v.len() as i32 }
fn same(s: String) -> String { s }
fn looks(s: &S) -> i32 { s.n.wrapping_add(s.b.len() as i32) }
fn longest(v: &Vec<String>) -> String { let mut best = String::new(); for s in v { if s.len() > best.len() { best = s.clone(); } } best }
fn add(s: &mut String, t: &str) -> i32 { s.push_str(t); s.len() as i32 }
fn grow(v: &mut Vec<i32>, n: i32) -> i32 { v.push(n); v.len() as i32 }
fn bump(s: &mut S, by: i32) -> i32 { s.n = s.n.wrapping_add(by); s.a.push('+'); s.n }
fn two(a: String, b: i32) -> String { a + &b.to_string() }
fn many(mut a: String, b: S, n: i32, c: String, v: Vec<i32>, d: String) -> String { if n > 3 || n < 0 { return a; } let t = b.a; a.push_str(&c); if n > 0 { a += &t; return many(d, mk(n), n - 1, a, v, c); } for x in v { a += &x.to_string(); } a }
fn pick(a: C, mut b: C, x: String, y: &str, c: C, d: C) -> C { b.n = b.n.wrapping_add(a.n); if y == \"abc\" { return c; } if x.is_empty() { d } else { b } }
impl S { fn give(self, a: String, mut b: Vec<i32>, c: &str, d: [String; 2]) -> S { if c.is_empty() { return self; } b.push(self.n); S { a, b, n: d[0].len() as i32 } } }
fn glue(a: &str, n: i32, b: &str) -> String { format!(\"{a}{n}{b}\") }
fn fill(v: &mut [i32], x: i32) { for y in v.iter_mut() { *y = x; } }
";
const TYPES: [&str; 15] = ["i32", "i32", "usize", "bool", "char", "C", "&'static str", "String", "String", "Vec<i32>", "Vec<String>", "Vec<C>", "S", "T", "[String; 2]"];
fn copies(t: &str) -> bool { matches!(t, "i32" | "usize" | "bool" | "char" | "C" | "&'static str") }

#[derive(Clone)]
struct Var {
    name: String,
    ty: &'static str,
    mutable: bool,
    /// `&` or `&mut` for a parameter or loop variable of that kind.
    by: &'static str,
}

struct Gen { r: Rng, vars: Vec<Var>, names: usize, loops: usize, ret: &'static str, budget: i32, moving: usize, keeping: bool }

impl Gen {
    fn ty(&mut self) -> &'static str { self.r.pick(&TYPES) }
    fn name(&mut self) -> String { self.names += 1; format!("v{}", self.names) }

    /// A place of this type: a variable, or a part of one.
    fn place(&mut self, ty: &str, change: bool) -> Option<String> {
        let mut found = vec![];
        let i = self.r.pick(&["0", "0", "1", "2"]);
        for v in &self.vars {
            if change && (v.by == "&" || v.by.is_empty() && !v.mutable) { continue }
            let n = &v.name;
            let star = if v.by.is_empty() { n.clone() } else { format!("(*{n})") };
            let parts: &[(&str, &str)] = match v.ty {
                "S" => &[("String", ".a"), ("Vec<i32>", ".b"), ("i32", ".n"), ("i32", ".b[I]")],
                "T" => &[("S", ".s"), ("String", ".s.a"), ("Vec<i32>", ".s.b"), ("S", ".v[I]"), ("char", ".c"), ("[String; 2]", ".w"), ("String", ".w[0]"), ("String", ".v[I].a")],
                "C" => &[("i32", ".n"), ("&'static str", ".t")],
                "Vec<i32>" => &[("i32", "[I]")],
                "Vec<String>" => &[("String", "[I]")],
                "Vec<C>" => &[("C", "[I]"), ("i32", "[I].n"), ("&'static str", "[I].t")],
                "[String; 2]" => &[("String", "[1]")],
                _ => &[],
            };
            if v.ty == ty { found.push(star); }
            for (t, p) in parts { if *t == ty { found.push(format!("{n}{}", p.replace('I', i))) } }
        }
        if found.is_empty() { return None }
        Some(found.swap_remove(self.r.below(found.len())))
    }

    /// A condition, in which rustc wants no bare struct literal.
    fn condition(&mut self, d: usize) -> String {
        let outer = std::mem::replace(&mut self.loops, 0);
        let c = self.expr("bool", d);
        self.loops = outer;
        if c.contains('{') { format!("({c})") } else { c }
    }

    /// What may leave the expression, function or loop.
    fn leave(&mut self) -> String {
        match self.r.below(3) {
            0 if self.loops > 0 => "break".into(),
            1 if self.loops > 0 => "continue".into(),
            _ if self.ret == "()" => "return".into(),
            _ => format!("return {}", self.expr(self.ret, 1)),
        }
    }

    fn expr(&mut self, ty: &'static str, depth: usize) -> String {
        self.budget -= 1;
        let depth = if self.budget < 0 { 0 } else { depth };
        if self.r.chance(if depth == 0 { 60 } else { 35 }) && let Some(p) = self.place(ty, false) {
            return if copies(ty) || self.r.chance(self.moving) { p } else { format!("{p}.clone()") };
        }
        if depth == 0 { return self.simple(ty) }
        let d = depth - 1;
        match self.r.below(16) {
            0 => { let c = self.condition(d); return format!("if {c} {{ {} }} else {{ {} }}", self.expr(ty, d), self.expr(ty, d)) }
            1 => { let c = self.condition(d); return format!("if {c} {{ {} }} else {{ {} }}", self.expr(ty, d), self.leave()) }
            2 => {
                let n = self.vars.len();
                let s = self.statement(d);
                let e = self.expr(ty, d);
                self.vars.truncate(n);
                return format!("{{ {s} {e} }}");
            }
            3 => {
                let outer = std::mem::replace(&mut self.loops, 0);
                let (c, a, b) = (self.condition(d), self.expr(ty, d), self.expr(ty, d));
                self.loops = outer;
                return format!("loop {{ if {c} {{ break {a}; }} break {b}; }}");
            }
            _ => {}
        }
        // The first argument is a copy, whatever happens to the variable then.
        if ty == "String" && self.r.chance(25) && let Some(p) = self.place("&'static str", true) {
            return format!("glue({p}, {{ {p} = {}; {} }}, {})", self.expr("&'static str", d), self.expr("i32", d), self.borrow("str", d));
        }
        match ty {
            "i32" => match self.r.below(12) {
                0 => format!("eat({})", self.expr("String", d)),
                1 => format!("eats({})", self.expr("S", d)),
                2 => format!("eatv({})", self.expr("Vec<i32>", d)),
                3 => format!("looks({})", self.borrow("S", d)),
                4 => format!("sum({})", self.borrow("[i32]", d)),
                5 => format!("{}.wrapping_mul({})", self.place("i32", false).unwrap_or("3i32".into()), self.expr("i32", d)),
                6 | 7 => match self.r.below(3) {
                    0 => if let Some(p) = self.place("String", true) { format!("add(&mut {p}, {})", self.borrow("str", d)) } else { "4".into() },
                    1 => if let Some(p) = self.place("Vec<i32>", true) { format!("grow(&mut {p}, {})", self.expr("i32", d)) } else { "5".into() },
                    _ => if let Some(p) = self.place("S", true) { format!("bump(&mut {p}, {})", self.expr("i32", d)) } else { "6".into() },
                },
                8 => if let Some(p) = self.place("Vec<i32>", true) { format!("{p}.{}({})", self.r.pick(&["remove", "swap_remove"]), self.expr("usize", d)) } else { "7".into() },
                9 => format!("({}) as i32", self.expr("usize", d)),
                10 => format!("{}.{}", self.expr("S", d), self.r.pick(&["n", "b[0]", "b.len() as i32"])),
                _ => self.simple(ty),
            },
            "usize" => match self.r.below(5) {
                0 => format!("len({})", self.borrow("str", d)),
                1 | 2 => { let t = self.r.pick(&["String", "Vec<i32>", "Vec<String>"]); match self.place(t, false) { Some(p) => format!("{p}.len()"), None => self.simple(ty) } }
                3 => format!("{}.len()", self.expr("String", d)).replacen("if", "(if", 0),
                _ => self.simple(ty),
            },
            "bool" => match self.r.below(8) {
                0 | 1 => { let t = self.ty(); format!("{} == {}", self.operand(t), self.operand(t)) }
                2 => format!("{} < {}", self.operand("i32"), self.operand("i32")),
                3 => format!("{}.{}({})", self.operand("String"), self.r.pick(&["starts_with", "contains", "ends_with"]), self.borrow("str", d)),
                4 => format!("{}.is_empty()", self.operand("Vec<i32>")),
                5 => format!("{}.contains(&{})", self.operand("Vec<i32>"), self.operand("i32")),
                6 => format!("{} != {}", self.borrow("str", d), self.borrow("str", d)),
                _ => format!("({} && {})", self.expr("bool", d), self.expr("bool", d)),
            },
            "String" => match self.r.below(13) {
                12 => format!("many({}, {}, {}, {}, {}, {})", self.expr("String", d), self.expr("S", d), self.expr("i32", d), self.expr("String", d), self.expr("Vec<i32>", d), self.expr("String", d)),
                0 | 1 => format!("{} + {}", self.operand("String"), self.borrow("str", d)),
                2 => format!("same({})", self.expr("String", d)),
                3 => format!("two({}, {})", self.expr("String", d), self.expr("i32", d)),
                4 => { let t = self.ty(); let (a, b) = (self.shown(t), self.expr("i32", d)); format!("format!(\"{{:?}}-{{}}\", {a}, {b})") }
                5 => { let t = self.r.pick(&["i32", "usize", "bool", "char", "&'static str", "String"]); format!("{}.to_string()", self.operand(t)) }
                6 => format!("longest({})", self.borrow("Vec<String>", d)),
                7 => format!("{}.{}", self.borrow("str", d).trim_start_matches('&'), self.r.pick(&["repeat(2)", "replace('a', \"bc\")", "to_ascii_uppercase()", "trim().to_string()"])),
                8 => format!("{}.{}", self.operand("Vec<String>"), self.r.pick(&["concat()", "join(\", \")"])),
                9 => if let Some(p) = self.place("Vec<String>", true) { format!("{p}.{}({})", self.r.pick(&["remove", "swap_remove"]), self.expr("usize", d)) } else { self.simple(ty) },
                10 => format!("{}.a", self.expr("S", d)),
                _ => self.simple(ty),
            },
            "Vec<i32>" => match self.r.below(6) {
                0 => format!("vec![{}, {}]", self.expr("i32", d), self.expr("i32", d)),
                1 => format!("vec![{}; {}]", self.expr("i32", d), self.r.pick(&["0", "1", "3"])),
                2 => format!("{}.to_vec()", self.borrow("[i32]", d).trim_start_matches('&')),
                3 => format!("{}.b", self.expr("S", d)),
                _ => self.simple(ty),
            },
            "Vec<String>" => match self.r.below(4) {
                0 => format!("vec![{}, {}, {}]", self.expr("String", d), self.expr("String", d), self.expr("String", d)),
                1 => format!("vec![{}; {}]", self.expr("String", d), self.r.pick(&["0", "2"])),
                _ => self.simple(ty),
            },
            "S" => match self.r.below(6) {
                5 => format!("{}.give({}, {}, {}, {})", self.expr("S", d), self.expr("String", d), self.expr("Vec<i32>", d), self.borrow("str", d), self.expr("[String; 2]", d)),
                0 | 1 => format!("S {{ b: {}, n: {}, a: {} }}", self.expr("Vec<i32>", d), self.expr("i32", d), self.expr("String", d)),
                2 => format!("{}.s", self.expr("T", d)),
                _ => self.simple(ty),
            },
            "T" => match self.r.below(4) {
                0 => format!("T {{ s: {}, v: vec![{}], c: {}, w: {} }}", self.expr("S", d), self.expr("S", d), self.expr("char", d), self.expr("[String; 2]", d)),
                _ => self.simple(ty),
            },
            "C" => match self.r.below(3) {
                0 => format!("pick({}, {}, {}, {}, {}, {})", self.expr("C", d), self.expr("C", d), self.expr("String", d), self.borrow("str", d), self.expr("C", d), self.expr("C", d)),
                1 => format!("C {{ n: {}, t: {} }}", self.expr("i32", d), self.expr("&'static str", d)),
                _ => self.simple(ty),
            },
            "[String; 2]" => format!("[{}, {}]", self.expr("String", d), self.expr("String", d)),
            _ => self.simple(ty),
        }
    }

    /// Something to call a method on.
    fn operand(&mut self, ty: &'static str) -> String {
        if self.r.chance(75) && let Some(p) = self.place(ty, false) { return p }
        self.simple(ty)
    }
    /// An argument of a print.
    fn shown(&mut self, ty: &'static str) -> String {
        match self.r.below(20) {
            0..=4 => self.expr(ty, 1),
            5..=9 => format!("&{}", self.operand(ty)),
            10 => format!("&mut {}", self.operand(ty)),
            11 => format!("(&mut {}).clone()", self.operand(ty)),
            _ => self.operand(ty),
        }
    }

    fn simple(&mut self, ty: &str) -> String {
        match ty {
            "i32" => self.r.pick(&["0", "1", "2", "-7", "40"]).into(),
            "usize" => self.r.pick(&["0", "1", "2"]).into(),
            "bool" => self.r.pick(&["true", "false", "cond"]).into(),
            "char" => self.r.pick(&["'a'", "'é'", "'\\n'"]).into(),
            "C" => format!("C {{ n: {}, t: \"t\" }}", self.r.below(3)),
            "&'static str" => self.r.pick(&["\"\"", "\"abc\"", "\"é a\""]).into(),
            "String" => self.r.pick(&["String::new()", "String::from(\"xyz\")", "\"a b\".to_string()", "format!(\"f{}\", 1)"]).into(),
            "Vec<i32>" if self.r.chance(5) => "Vec::new()".into(),
            "Vec<i32>" => self.r.pick(&["no()", "vec![1, 2, 3]", "vec![5; 4]"]).into(),
            "Vec<String>" => self.r.pick(&["none()", "vec![String::from(\"p\"), \"q\".to_string()]"]).into(),
            "Vec<C>" => self.r.pick(&["vec![C { n: 1, t: \"u\" }; 3]", "vec![C { n: 1, t: \"u\" }, C { n: 2, t: \"v\" }]"]).into(),
            "S" => format!("mk({})", self.r.below(5)),
            "T" => format!("mt({})", self.r.below(5)),
            _ => "[String::from(\"m\"), String::new()]".into(),
        }
    }

    /// A reference, as an argument.
    fn borrow(&mut self, ty: &'static str, d: usize) -> String {
        match ty {
            "str" => {
                if self.r.chance(20) { return self.operand("&'static str") }
                if self.r.chance(15) { return format!("&{}", self.expr("String", d)) }
                let p = self.operand("String");
                match self.r.below(6) { 0 => format!("&{p}[1..]"), 1 => format!("{p}.trim()"), 2 => format!("{p}.as_str()"), _ => format!("&{p}") }
            }
            "[i32]" => {
                if self.r.chance(15) { return format!("&{}", self.expr("Vec<i32>", d)) }
                let p = self.operand("Vec<i32>");
                match self.r.below(5) { 0 => format!("&{p}[..1]"), 1 => format!("&{p}[1..]"), _ => format!("&{p}") }
            }
            _ => if self.r.chance(25) { format!("&{}", self.expr(ty, d)) } else { format!("&{}", self.operand(ty)) },
        }
    }

    fn block(&mut self, depth: usize) -> String {
        let n = self.vars.len();
        let count = 1 + self.r.below(3);
        let s: Vec<String> = (0..count).map(|_| self.statement(depth)).collect();
        self.vars.truncate(n);
        s.join(" ")
    }

    fn statement(&mut self, depth: usize) -> String {
        if self.budget < 0 { return String::new() }
        self.budget -= 1;
        let d = depth.saturating_sub(1);
        match self.r.below(if depth == 0 { 18 } else { 31 }) {
            0 | 1 if self.keeping && self.r.chance(60) => {
                // Keep a reference, now and then to a value that has no other name.
                let ty = self.r.pick(&["String", "String", "Vec<i32>", "Vec<String>", "S", "T", "i32", "C", "[String; 2]"]);
                let by = self.r.pick(&["&", "&", "&mut"]);
                let of = match self.place(ty, by == "&mut") { Some(p) if self.r.chance(85) => p, _ => format!("({})", self.simple(ty)) };
                let name = self.name();
                self.vars.push(Var { name: name.clone(), ty, mutable: false, by });
                format!("let {name} = {by}{}{of};", if by == "&" { "" } else { " " })
            }
            0..=4 => {
                let (ty, mutable) = (self.ty(), self.r.chance(65));
                let e = self.expr(ty, depth);
                let name = self.name();
                let s = format!("let {}{name}: {ty} = {e};", if mutable { "mut " } else { "" });
                self.vars.push(Var { name, ty, mutable, by: "" });
                s
            }
            5 | 6 => { let t = self.ty(); match self.place(t, true) { Some(p) => format!("{p} = {};", self.expr(t, depth)), None => String::new() } }
            7 => if let Some(p) = self.place("String", true) {
                match self.r.below(6) {
                    0 => format!("{p} += {};", self.borrow("str", d)),
                    1 => format!("{p}.push_str({});", self.borrow("str", d)),
                    2 => format!("{p}.push({});", self.expr("char", d)),
                    3 => format!("{p}.truncate({});", self.expr("usize", d)),
                    4 => format!("{p}.insert({}, {});", self.expr("usize", d), self.expr("char", d)),
                    _ => format!("{p}.insert_str({}, {});", self.expr("usize", d), self.borrow("str", d)),
                }
            } else { String::new() },
            8 | 9 => {
                let (list, elem) = self.r.pick(&[("Vec<String>", "String"), ("Vec<String>", "String"), ("Vec<C>", "C")]);
                let Some(p) = self.place(list, true) else { return String::new() };
                // Its own element, which moves when it grows.
                if elem == "C" && self.r.chance(40) {
                    return self.r.pick(&["P.push(P[0]);", "P.insert(1, P[0]);", "P.resize(9, P[1]);"]).replace('P', &p);
                }
                match self.r.below(9) {
                    0..=2 => format!("{p}.push({});", self.expr(elem, depth)),
                    3 => format!("{p}.insert({}, {});", self.expr("usize", d), self.expr(elem, d)),
                    4 => format!("{p}.truncate({});", self.expr("usize", d)),
                    5 => format!("{p}.extend_from_slice({});", self.borrow(list, d)),
                    6 => format!("{p}.resize({}, {});", self.expr("usize", d), self.expr(elem, d)),
                    7 => match self.place(list, true) { Some(q) => format!("{p}.append(&mut {q});"), None => String::new() },
                    _ => format!("{p}.{}();", self.r.pick(&[if elem == "C" { "reverse" } else { "sort" }, "clear", "reverse"])),
                }
            }
            10 => if let Some(p) = self.place("Vec<i32>", true) {
                match self.r.below(8) {
                    0 | 1 => format!("{p}.push({});", self.expr("i32", depth)),
                    2 => format!("{p}.insert({}, {});", self.expr("usize", d), self.expr("i32", d)),
                    3 => format!("{p}.extend_from_slice({});", self.borrow("[i32]", d)),
                    4 => format!("fill(&mut {p}{}, {});", self.r.pick(&["", "[1..]", "[..]"]), self.expr("i32", d)),
                    5 => format!("{p}.swap({}, {});", self.expr("usize", d), self.expr("usize", d)),
                    6 => format!("{p}.resize({}, {});", self.expr("usize", d), self.expr("i32", d)),
                    _ => format!("{p}.{}();", self.r.pick(&["sort", "clear", "reverse"])),
                }
            } else { String::new() },
            11..=13 => { let (s, t) = (self.ty(), self.ty()); format!("println!(\"{{:?}} {{:?}}\", {}, {});", self.shown(s), self.shown(t)) }
            14 => { let t = self.ty(); format!("{};", self.expr(t, depth)) }
            15 => { let t = self.ty(); format!("let _ = {};", self.expr(t, depth)) }
            16 => {
                // Given a value later, perhaps.
                let ty = self.ty();
                let name = self.name();
                let (c, e, f) = (self.condition(d), self.expr(ty, d), self.expr(ty, d));
                let s = if self.r.chance(70) { format!("let {name}: {ty}; if {c} {{ {name} = {e}; }} else {{ {name} = {f}; }}") } else { format!("let mut {name}: {ty}; if {c} {{ {name} = {e}; }}") };
                self.vars.push(Var { name, ty, mutable: false, by: "" });
                s
            }
            17 => { let c = self.condition(d); format!("if {c} {{ {}; }}", self.leave()) }
            18 | 19 => { let c = self.condition(d); format!("if {c} {{ {} }} else {{ {} }}", self.block(d), self.block(d)) }
            20 => {
                self.loops += 1;
                let name = self.name();
                self.vars.push(Var { name: name.clone(), ty: "i32", mutable: false, by: "" });
                let b = self.block(d);
                self.vars.pop();
                self.loops -= 1;
                format!("for {name} in 0..{} {{ {b} }}", 1 + self.r.below(4))
            }
            21 => {
                self.loops += 1;
                let (name, c) = (self.name(), self.condition(d));
                let b = self.block(d);
                self.loops -= 1;
                format!("let mut {name} = 0; while {c} {{ {name} += 1; if {name} > 3 {{ break; }} {b} }}")
            }
            22 | 23 => self.sometimes_moved(d),
            24 | 25 => {
                // Mostly true, as what comes after it should run too.
                let (s, t) = (self.ty(), self.ty());
                let (c, a, b) = (self.condition(d), self.expr(s, d), self.expr(t, d));
                match self.r.below(4) {
                    0 => format!("assert!({c} || len(\"a\") == 1, \"{{:?}} {{:?}}\", {a}, {b});"),
                    1 => format!("assert_eq!({}, {}, \"{{:?}}\", {b});", self.shown(s), self.shown(s)),
                    2 => format!("assert_ne!(({a}).clone(), {}, \"{{:?}}\", {b});", self.shown(s)),
                    _ => format!("assert_eq!(len({}), len(\"xyz\"), \"{{:?}} {{:?}}\", {a}, {b});", self.r.pick(&["\"abc\"", "&\"abc\".to_string()"])),
                }
            }
            _ => self.for_each(d),
        }
    }

    /// A variable of an inner scope that is moved away, or a part of it, on some paths.
    fn sometimes_moved(&mut self, d: usize) -> String {
        let ty = self.r.pick(&["S", "T", "String", "Vec<String>", "[String; 2]"]);
        let parts: &[&str] = match ty { "S" => &["", ".a", ".b"], "T" => &["", ".s", ".s.a", ".v", ".w"], _ => &[""] };
        let (name, part) = (self.name(), self.r.pick(parts));
        let first = self.expr(ty, d);
        let n = self.vars.len();
        self.vars.push(Var { name: name.clone(), ty, mutable: true, by: "" });
        let (before, c) = (self.block(d), self.condition(d));
        self.vars.truncate(n);
        let new = self.expr(ty, d);
        let again = self.r.chance(30);
        let after = if again { format!("{name} = {new};") } else { self.leave() };
        let inner = if self.r.chance(50) { format!(" {after}") } else { String::new() };
        let outer = if self.r.chance(50) { format!("{name} = {new}; ") } else { String::new() };
        let rest = self.block(d);
        format!("{{ let mut {name}: {ty} = {first}; {before} if {c} {{ let _to = {name}{part};{inner} }} {outer}{rest} }}")
    }

    fn for_each(&mut self, d: usize) -> String {
        let (list, elem) = self.r.pick(&[("Vec<i32>", "i32"), ("Vec<String>", "String"), ("Vec<String>", "String"), ("[String; 2]", "String"), ("String", "char"), ("String", "&'static str")]);
        let of = if self.r.chance(80) { self.operand(list) } else { self.expr(list, d) };
        // Pon wants to know at the head of the loop what the elements are.
        let of = if of == "Vec::new()" { if list == "Vec<i32>" { "no()" } else { "none()" }.to_string() } else { of };
        let of = if of.contains('{') { format!("({of})") } else { of };
        let name = self.name();
        let (head, by, extra) = match (list, self.r.below(5)) {
            ("String", _) if elem == "char" => (format!("{name} in {of}.chars()"), "", None),
            ("String", k) => (format!("{name} in {of}.{}", ["split(' ')", "split_whitespace()", "lines()", "split(\"a\")", "split('b')"][k]), "&", None),
            (_, 0) if list != "[String; 2]" => (format!("{name} in {of}"), "", None),
            (_, 1) => (format!("{name} in &mut {of}"), "&mut", None),
            (_, 2) => (format!("(i{name}, {name}) in {of}.iter().enumerate()"), "&", Some(format!("i{name}"))),
            (_, 3) => (format!("{name} in {of}.iter()"), "&", None),
            _ => (format!("{name} in &{of}"), "&", None),
        };
        let n = self.vars.len();
        if let Some(i) = extra { self.vars.push(Var { name: i, ty: "usize", mutable: false, by: "" }) }
        // A part of a text is looked at only by its own statement.
        if elem != "&'static str" { self.vars.push(Var { name: name.clone(), ty: elem, mutable: false, by }) }
        self.loops += 1;
        let b = self.block(d);
        self.loops -= 1;
        self.vars.truncate(n);
        let head_of_body = if elem == "&'static str" { format!("println!(\"{{:?}} {{}}\", {name}, len({name}));") } else { String::new() };
        format!("for {head} {{ {head_of_body} {b} }}")
    }

    fn function(&mut self, name: &str) -> String {
        self.vars.clear();
        self.budget = 45;
        self.moving = self.r.pick(&[0, 5, 10, 30]);
        self.keeping = self.r.chance(40);
        self.ret = if name == "main" { "()" } else { self.r.pick(&["()", "i32", "String", "S", "Vec<String>", "T"]) };
        let mut params = vec![];
        if name != "main" {
            // With more than three, some do not fit in registers.
            let count = if self.r.chance(30) { 3 + self.r.below(4) } else { self.r.below(3) };
            for _ in 0..count {
                let (ty, by) = (self.r.pick(&["String", "Vec<i32>", "Vec<String>", "S", "T", "i32", "C", "[String; 2]"]), self.r.pick(&["", "", "&", "&mut"]));
                let (p, mutable) = (self.name(), self.r.chance(50) && by.is_empty());
                params.push((format!("{}{p}: {by}{}{ty}", if mutable { "mut " } else { "" }, if by == "&mut" { " " } else { "" }), ty, by));
                self.vars.push(Var { name: p, ty, mutable, by });
            }
        }
        let mut body = String::new();
        for _ in 0..3 + self.r.below(5) { body += "    "; body += &self.statement(3); body.push('\n') }
        let ret = self.ret;
        if ret != "()" { body += "    "; body += &self.expr(ret, 2); body.push('\n') }
        let list: Vec<String> = params.iter().map(|p| p.0.clone()).collect();
        let head = if ret == "()" { String::new() } else { format!(" -> {ret}") };
        let mut out = format!("fn {name}({}cond: bool){head} {{\n{body}}}\n", list.iter().map(|p| format!("{p}, ")).collect::<String>());
        if name == "main" { out = out.replace("(cond: bool)", "()").replace("{\n", "{\n    let cond = true;\n") }
        // Call it with both conditions.
        if name != "main" {
            let args = |r: &mut Rng, c: &str| {
                let mut g = Gen { r: Rng(r.next()), vars: vec![], names: 0, loops: 0, ret: "()", budget: 0, moving: 0, keeping: false };
                let a: Vec<String> = params.iter().map(|p| format!("{}{}{}", p.2, if p.2 == "&mut" { " " } else { "" }, g.simple(p.1).replace("cond", "true"))).collect();
                format!("{}{c}", a.iter().map(|a| format!("{a}, ")).collect::<String>())
            };
            let (a, b) = (args(&mut self.r, "true"), args(&mut self.r, "false"));
            if ret == "()" { out += &format!("fn {name}_calls() {{ {name}({a}); {name}({b}); }}\n") } else {
                out += &format!("fn {name}_calls() {{ println!(\"{{:?}}\", {name}({a})); println!(\"{{:?}}\", {name}({b})); }}\n");
            }
        }
        out
    }

    fn program(&mut self) -> String {
        let (f, g) = (self.function("f"), self.function("g"));
        let main = self.function("main").replacen("let cond = true;", "let cond = true;\n    f_calls();\n    g_calls();", 1);
        format!("{DECLS}{f}{g}{main}")
    }
}

#[test]
fn random_programs_agree_with_rustc() {
    if !have_rustc() { return }
    let mut hunt = Hunt::default();
    let var = |n: &str| std::env::var(n).ok().and_then(|s| s.parse().ok());
    let (seed, rounds) = (var("PON_FUZZ_SEED").unwrap_or(1), var("PON_FUZZ_ROUNDS").unwrap_or(2));
    let (mut both, mut neither, mut wrong, mut refused, mut ended) = (0, 0, 0, 0, 0);
    for round in 0..rounds {
        let mut r = Rng(seed + round);
        let programs: Vec<String> = (0..400).map(|_| Gen { r: Rng(r.next()), vars: vec![], names: 0, loops: 0, ret: "", budget: 0, moving: 0, keeping: false }.program()).collect();
        let dir = temp_dir("owned");
        let (mut srcs, mut ours) = (vec![], vec![]);
        for (src, theirs) in programs.iter().zip(rustc_rejects(&programs, &dir)) {
            let Some(ours_p) = hunt.check(src, theirs.as_deref()) else { continue };
            match (ours_p, theirs) {
                (Ok(p), None) => {
                    both += 1;
                    let end = attempt(|| run_all(&p, "main", 300_000));
                    let Ok(end) = end else { wrong += 1; hunt.note("broken", src); continue };
                    if end.2 != End::GaveUp { ended += 1; srcs.push(src.clone()); ours.push(end) }
                }
                (Ok(_), Some(e)) => { wrong += 1; hunt.accepted(&e, src) }
                (Err(d), Some(e)) => { neither += 1; if std::env::var("PON_FUZZ_WHY").is_ok() { eprintln!("!! {} {} // {e}", d[0].code, d[0].message) } }
                (Err(d), None) => {
                    let d = &d[0];
                    // rustc knows that a borrow is over when the function returns right after.
                    let known = ["unsupported", "borrow-conflict", "assign-while-borrowed"].contains(&d.code);
                    if !known { wrong += 1 }
                    refused += 1;
                    eprintln!("== only here {}: {} `{}`\n", d.code, d.message, &src[d.start as usize..d.end as usize]);
                    if !known { hunt.note(&format!("refused {}", d.code), src) }
                }
            }
        }
        for ((src, a), b) in srcs.iter().zip(&ours).zip(hunt.runs(&srcs, &dir)) {
            if b.1 == End::GaveUp { continue }
            if a.0 != b.0 || !same_end(&a.2, &b.1) { wrong += 1; hunt.note("differs", src) }
        }
    }
    eprintln!("seed {seed}: {both} accepted by both, of which {ended} ran, {neither} by neither, {refused} only by rustc, {wrong} wrong");
    hunt.finish(&temp_dir("reduce_owned"));
    assert_eq!(wrong, 0);
    assert!(both > 40 * rounds && neither > 40 * rounds && refused * 50 < both);
}
