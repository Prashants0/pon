//! Random patterns against rustc: whether they are accepted, and what the accepted ones do.
//! Most are nearly right, so there are arms missing, moves out of borrowed values, references
//! that are not there, and values used after a part of them was moved.
mod common;
use common::*;

const ITEMS: &str = "#[derive(Debug, Clone, Copy, PartialEq)] enum S { X, Y, Z }
#[derive(Debug, Clone, PartialEq)] enum E { A, B(i8), C { x: bool, y: Option<S> }, D(String, u8), F(S) }
#[derive(Debug, Clone, PartialEq)] struct P { s: S, t: String, o: Option<bool> }
const FIVE: u8 = 5; const LOW: i8 = -3; const YES: &str = \"yes\";
fn c(n: i32) -> bool { n % 2 == 0 }
";

struct Rng(u64);
impl Rng {
    fn below(&mut self, n: usize) -> usize {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ z >> 30).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ z >> 27).wrapping_mul(0x94D0_49BB_1331_11EB);
        ((z ^ z >> 31) % n as u64) as usize
    }
    fn chance(&mut self, percent: usize) -> bool { self.below(100) < percent }
    fn of<'a>(&mut self, list: &[&'a str]) -> &'a str { list[self.below(list.len())] }
}

#[derive(Clone)]
enum Ty { Bool, I8, U8, Char, Str, Text, S, E, P, Opt(Box<Ty>), Res(Box<Ty>, Box<Ty>), Tup(Vec<Ty>), Ref(Box<Ty>, bool) }
use Ty::*;

fn ty(r: &mut Rng, depth: u32) -> Ty {
    let n = if depth == 0 { 9 } else { 14 };
    match r.below(n) {
        0 => Bool, 1 => I8, 2 => U8, 3 => Char, 4 => Str, 5 => Text, 6 => S, 7 => E, 8 => P,
        9 | 10 => Opt(Box::new(ty(r, depth - 1))),
        11 => Res(Box::new(ty(r, depth - 1)), Box::new(ty(r, depth - 1))),
        _ => { let n = 2 + r.below(2); Tup((0..n).map(|_| ty(r, depth - 1)).collect()) }
    }
}
fn written(t: &Ty) -> String {
    match t {
        Bool => "bool".into(), I8 => "i8".into(), U8 => "u8".into(), Char => "char".into(), Str => "&'static str".into(), Text => "String".into(),
        S => "S".into(), E => "E".into(), P => "P".into(), Opt(t) => format!("Option<{}>", written(t)), Res(a, b) => format!("Result<{}, {}>", written(a), written(b)),
        Tup(l) => format!("({})", l.iter().map(written).collect::<Vec<_>>().join(", ")), Ref(t, m) => format!("&{}{}", if *m { "mut " } else { "" }, written(t)),
    }
}
fn value(r: &mut Rng, t: &Ty) -> String {
    match t {
        Bool => r.of(&["true", "false"]).into(), I8 => r.of(&["0", "1", "-3", "127", "-128", "7"]).into(), U8 => r.of(&["0", "1", "5", "255", "100"]).into(),
        Char => r.of(&["'a'", "'z'", "'é'", "'0'"]).into(), Str => r.of(&["\"yes\"", "\"no\"", "\"\""]).into(), Text => format!("{}.to_string()", r.of(&["\"yes\"", "\"no\"", "\"\""])),
        S => r.of(&["S::X", "S::Y", "S::Z"]).into(),
        E => match r.below(5) {
            0 => "E::A".into(), 1 => format!("E::B({})", value(r, &I8)), 2 => format!("E::C {{ x: {}, y: {} }}", value(r, &Bool), value(r, &Opt(Box::new(S)))),
            3 => format!("E::D({}, {})", value(r, &Text), value(r, &U8)), _ => format!("E::F({})", value(r, &S)),
        },
        P => format!("P {{ s: {}, t: {}, o: {} }}", value(r, &S), value(r, &Text), value(r, &Opt(Box::new(Bool)))),
        Opt(t) => if r.chance(30) { "None".into() } else { format!("Some({})", value(r, t)) },
        Res(a, b) => if r.chance(50) { format!("Ok({})", value(r, a)) } else { format!("Err({})", value(r, b)) },
        Tup(l) => format!("({})", l.iter().map(|t| value(r, t)).collect::<Vec<_>>().join(", ")),
        Ref(t, m) => format!("&{}{}", if *m { "mut " } else { "" }, value(r, t)),
    }
}

struct Maker<'a> { r: &'a mut Rng, names: Vec<String>, plain: bool }
impl Maker<'_> {
    /// How likely a part is looked into. `plain`: no names, as in one of several with `|`.
    fn pat(&mut self, t: &Ty, depth: u32) -> String {
        let r = self.r.below(100);
        if r < 12 || depth == 0 && r < 45 { return "_".into() }
        if r < 34 && !self.plain {
            let name = format!("n{}", self.names.len());
            self.names.push(name.clone());
            let how = match self.r.below(20) { 0 => "ref ", 1 => "ref mut ", 2 => "mut ", _ => "" };
            if depth > 0 && self.r.chance(15) { let p = self.pat(t, depth - 1); return format!("{how}{name} @ {}", if p.contains('|') { format!("({p})") } else { p }) }
            return format!("{how}{name}");
        }
        if r < 42 && depth > 0 {
            let old = std::mem::replace(&mut self.plain, true);
            let n = 2 + self.r.below(2);
            let list: Vec<String> = (0..n).map(|_| self.pat(t, depth - 1)).collect();
            self.plain = old;
            return format!("({})", list.join(" | "));
        }
        if r == 42 { return format!("&{}", self.pat(t, depth.saturating_sub(1))) }
        let next = depth.saturating_sub(1);
        let parts = |m: &mut Self, l: &[&Ty]| l.iter().map(|t| m.pat(t, next)).collect::<Vec<_>>();
        match t {
            Bool => self.r.of(&["true", "false"]).into(),
            I8 => self.r.of(&["0", "-3", "LOW", "i8::MIN..=-1", "0..=127", "1..", "..0", "0..", "-128..=0", "i8::MAX", "..=5"]).into(),
            U8 => self.r.of(&["0", "5", "FIVE", "0..5", "5..=255", "6..", "..=5", "..100", "100..=u8::MAX", "b'a'"]).into(),
            Char => self.r.of(&["'a'", "'a'..='z'", "'0'..='9'", "'\\0'..='z'", "'{'..", "..'a'"]).into(),
            Str => self.r.of(&["\"yes\"", "\"no\"", "YES", "\"\""]).into(),
            Text => "_".into(),
            S => self.r.of(&["S::X", "S::Y", "S::Z"]).into(),
            E => match self.r.below(7) {
                0 => "E::A".into(), 1 | 2 => format!("E::B({})", self.pat(&I8, next)),
                3 => match self.r.below(4) { 0 => "E::C { .. }".into(), 1 => format!("E::C {{ x: {}, .. }}", self.pat(&Bool, next)), _ => { let l = parts(self, &[&Bool, &Opt(Box::new(S))]); format!("E::C {{ y: {}, x: {} }}", l[1], l[0]) } },
                4 | 5 => if self.r.chance(30) { "E::D(..)".into() } else { format!("E::D({})", parts(self, &[&Text, &U8]).join(", ")) },
                _ => format!("E::F({})", self.pat(&S, next)),
            },
            P => { let l = parts(self, &[&S, &Text, &Opt(Box::new(Bool))]); if self.r.chance(40) { format!("P {{ s: {}, .. }}", l[0]).replace("n9", "n9") } else { format!("P {{ s: {}, t: {}, o: {} }}", l[0], l[1], l[2]) } }
            Opt(t) => if self.r.chance(35) { "None".into() } else { format!("Some({})", self.pat(t, next)) },
            Res(a, b) => if self.r.chance(50) { format!("Ok({})", self.pat(a, next)) } else { format!("Err({})", self.pat(b, next)) },
            Tup(l) => if self.r.chance(15) { format!("({}, ..)", self.pat(&l[0], next)) } else { let l = parts(self, &l.iter().collect::<Vec<_>>()); format!("({})", l.join(", ")) },
            Ref(t, m) => if self.r.chance(25) { format!("&{}{}", if *m { "mut " } else { "" }, self.pat(t, next)) } else { self.pat(t, depth) },
        }
    }
}

/// A function that takes a value apart, and a `main` that calls it with a few.
fn program(r: &mut Rng) -> String {
    let inner = ty(r, 2);
    let t = match r.below(10) { 0..=1 => Ref(Box::new(inner), false), 2 => Ref(Box::new(inner), true), _ => inner };
    // The names that the pattern text really has: some are lost where `..` stands for them.
    let show = |names: &[String], p: &str| names.iter().filter(|n| p.split(|c: char| !c.is_alphanumeric()).any(|w| w == *n)).map(|n| format!("print!(\" {{:?}}\", {n});")).collect::<String>();
    let pat = |r: &mut Rng, depth| { let mut m = Maker { r, names: vec![], plain: false }; let p = m.pat(&t, depth); let s = show(&m.names, &p); (p, s) };
    let of = |r: &mut Rng| r.of(&["v", "v", "v", "v", "v.clone()", "&v", "&mut v"]).to_string();
    let after = |r: &mut Rng| r.of(&["", "", "println!(\" {v:?}\");", "let w = v; println!(\" {w:?}\");"]).to_string();
    let body = match r.below(12) {
        0..=6 => {
            let n = 1 + r.below(5);
            let mut arms = String::new();
            for i in 0..n {
                let (p, s) = pat(r, 3);
                let guard = match r.below(8) { 0 => " if c(k)", 1 => " if c(k + 1)", _ => "" };
                arms += &format!("{p}{guard} => {{ print!(\"{i}\"); {s} }}\n");
            }
            if r.chance(55) { arms += "_ => print!(\"other\"),\n" }
            format!("match {} {{\n{arms}}}\n{}", of(r), after(r))
        }
        7 => { let (p, s) = pat(r, 1); format!("let {p} = {}; {s} {}", of(r), after(r)) }
        8 | 9 => { let (p, s) = pat(r, 3); format!("if let {p} = {} {{ print!(\"yes\"); {s} }} else {{ print!(\"no\"); {} }} {}", of(r), after(r), after(r)) }
        10 => { let (p, s) = pat(r, 3); format!("let {p} = {} else {{ print!(\"no\"); return; }}; {s} {}", of(r), after(r)) }
        _ => { let (p, _) = pat(r, 2); let (q, s) = pat(r, 2); format!("let b = matches!({}, {p}); print!(\"{{b}}\"); if let {q} = v && c(k) {{ {s} }}", r.of(&["v", "&v"])) }
    };
    let values: Vec<String> = (0..3).map(|i| format!("{i} => {}", value(r, &t))).collect();
    let calls = if let Ref(t, m) = &t {
        let one = if *m { "mut " } else { "" };
        (0..3).map(|k| format!("let {one}x: {} = {}; f(&{one}x, {k}); println!();", written(t), value(r, t))).collect::<String>()
    } else { format!("for k in 0..3 {{ f(match k {{ {}, _ => return }}, k); println!(); }}", values.join(", ")) };
    format!("{ITEMS}fn f(mut v: {}, k: i32) {{\n{body}\n}}\nfn main() {{ {calls} }}", written(&t))
}

#[test]
fn random_patterns() {
    let get = |name: &str, or: usize| std::env::var(name).ok().and_then(|n| n.parse().ok()).unwrap_or(or);
    // `TOVI_CASES` and `TOVI_SEED` ask for more or others.
    let (count, seed) = (get("TOVI_CASES", 1500), get("TOVI_SEED", 1));
    if !have_rustc() { return }
    let mut r = Rng(seed as u64);
    let (mut both, mut neither, mut unsupported, mut refused, mut wrong) = (0, 0, 0, 0, 0);
    let mut left = count;
    while left > 0 {
        let n = left.min(500);
        left -= n;
        let srcs: Vec<String> = (0..n).map(|_| program(&mut r)).collect();
        let theirs = rustc_rejects(&srcs, &temp_dir("patterns"));
        let mut runs = vec![];
        for (src, their) in srcs.into_iter().zip(theirs) {
            let shown = |s: &str| s[ITEMS.len()..].to_string();
            match (compile(&src), their) {
                (Ok(_), None) => runs.push(src),
                (Err(_), Some(_)) => neither += 1,
                (Ok(_), Some(e)) => { wrong += 1; eprintln!("== accepted, but rustc says {e}\n{}", shown(&src)) }
                // References to references are not supported, and the like.
                (Err(d), None) if d[0].code == "unsupported" => unsupported += 1,
                (Err(d), None) => { refused += 1; eprintln!("== only here {:?}: {}\n{}", d[0].code, d[0].message, shown(&src)) }
            }
        }
        both += runs.len();
        let theirs = rustc_run_all(&runs, &temp_dir("patterns"));
        for (src, their) in runs.iter().zip(theirs) {
            let ours = run(&compile(src).unwrap_or_else(|_| panic!("accepted before")), "main", 1_000_000);
            if ours != their { wrong += 1; eprintln!("== ours {ours:?}, rustc {their:?}\n{}", &src[ITEMS.len()..]) }
        }
    }
    eprintln!("patterns: {both} run by both, {neither} refused by both, {unsupported} not supported, {refused} more only here, {wrong} wrong");
    assert!(both > count / 10 && neither > count / 10);
    // Such as `_ | 1` for a `&mut` that was moved, of which rustc looks at nothing.
    assert!(wrong == 0 && refused <= count / 500);
}
