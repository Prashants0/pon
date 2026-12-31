//! Random assignments whose value is made from what the place held before: read by name, through
//! a reference that was made earlier, or by a pattern. A value must be complete before anything
//! of it is written there. `TOVI_SAVE=FILE` also writes them as one program, for native runs.
mod common;
use common::*;
use std::fmt::Write;

const ITEMS: &str = "#[derive(Debug, Clone, Copy, PartialEq)] struct S { a: i64, b: i64 }
#[derive(Debug, Clone, Copy, PartialEq)] struct L { a: i64, b: u8, c: i64, d: S, e: i64 }
#[derive(Debug, Clone, Copy, PartialEq)] enum E { A(i64, i64), B(u8, S), C { x: i64, y: i64, z: L }, D }
#[derive(Debug, Clone, Copy, PartialEq)] enum F { A(i64, i64), B(u8), C }
fn yes(n: i64) -> bool { n >= -1000000 }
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
}

#[derive(Clone, PartialEq)]
enum Ty { Num, Byte, S, L, E, F, Tup(Vec<Ty>), Arr(Box<Ty>, usize), Opt(Box<Ty>), Res(Box<Ty>, Box<Ty>) }
use Ty::*;

fn ty(r: &mut Rng, deep: usize) -> Ty {
    match r.below(if deep == 0 { 6 } else { 11 }) {
        0 => Num, 1 => Byte, 2 => S, 3 => L, 4 => E, 5 => F,
        6 | 7 => Tup((0..2 + r.below(3)).map(|_| ty(r, deep - 1)).collect()),
        8 => Arr(Box::new(ty(r, deep - 1)), 2 + r.below(4)),
        9 => Opt(Box::new(ty(r, deep - 1))),
        _ => Res(Box::new(ty(r, deep - 1)), Box::new(ty(r, 0))),
    }
}
fn name(t: &Ty) -> String {
    match t {
        Num => "i64".into(), Byte => "u8".into(), S => "S".into(), L => "L".into(), E => "E".into(), F => "F".into(),
        Tup(p) => format!("({})", p.iter().map(name).collect::<Vec<_>>().join(", ")),
        Arr(t, n) => format!("[{}; {n}]", name(t)),
        Opt(t) => format!("Option<{}>", name(t)),
        Res(t, e) => format!("Result<{}, {}>", name(t), name(e)),
    }
}
/// The variants with the types in them, as patterns or values with `{0}`, `{1}` for those.
fn ways(t: &Ty) -> Vec<(&'static str, Vec<Ty>)> {
    match t {
        E => vec![("E::A({0}, {1})", vec![Num, Num]), ("E::B({0}, {1})", vec![Byte, S]), ("E::C { x: {0}, y: {1}, z: {2} }", vec![Num, Num, L]), ("E::D", vec![])],
        F => vec![("F::A({0}, {1})", vec![Num, Num]), ("F::B({0})", vec![Byte]), ("F::C", vec![])],
        Opt(t) => vec![("Some({0})", vec![(**t).clone()]), ("None", vec![])],
        Res(t, e) => vec![("Ok({0})", vec![(**t).clone()]), ("Err({0})", vec![(**e).clone()])],
        _ => vec![],
    }
}
fn fill(form: &str, with: &[String]) -> String {
    let mut s = form.to_string();
    for (i, w) in with.iter().enumerate() { s = s.replace(&format!("{{{i}}}"), w) }
    s
}
/// What can be read somewhere without a pattern: `at` is a place, or a reference to one.
fn parts(at: &str, whole: &str, t: &Ty, out: &mut Vec<(String, Ty)>) {
    out.push((whole.into(), t.clone()));
    let mut part = |p: String, t: &Ty| parts(&p, &p, t, out);
    match t {
        S => for f in ["a", "b"] { part(format!("{at}.{f}"), &Num) },
        L => for (f, t) in [("a", Num), ("b", Byte), ("c", Num), ("d", S), ("e", Num)] { part(format!("{at}.{f}"), &t) },
        Tup(p) => for (i, t) in p.iter().enumerate() { part(format!("{at}.{i}"), t) },
        Arr(t, n) => for i in 0..*n { part(format!("{at}[{i}]"), t) },
        _ => {}
    }
}
/// A value of type `t` made of `from`.
fn value(r: &mut Rng, t: &Ty, from: &[(String, Ty)], top: bool) -> String {
    let same: Vec<&(String, Ty)> = from.iter().filter(|f| f.1 == *t).collect();
    if !same.is_empty() && r.chance(if top { 3 } else { 45 }) { return same[r.below(same.len())].0.clone() }
    if top && r.chance(30) {
        let n = value(r, &Num, from, false);
        let mut v = || value(r, t, from, false);
        let (a, b) = (v(), v());
        return match r.below(4) {
            0 => format!("if yes({n}) {{ {a} }} else {{ {b} }}"),
            1 => format!("{{ let n = {n}; if n == 77 {{ {b} }} else {{ {a} }} }}"),
            2 => format!("match {n} {{ 77 => {b}, _ => {a} }}"),
            _ => format!("loop {{ if yes({n}) {{ break {a}; }} }}"),
        };
    }
    let mut v = |t: &Ty| value(r, t, from, false);
    match t {
        Num | Byte => {
            let all: Vec<&(String, Ty)> = from.iter().filter(|f| matches!(f.1, Num | Byte)).collect();
            if all.is_empty() || r.chance(8) { return format!("{}", r.below(100)) }
            let (f, have) = all[r.below(all.len())];
            if have == t { f.clone() } else { format!("{f} as {}", name(t)) }
        }
        S => format!("S {{ a: {}, b: {} }}", v(&Num), v(&Num)),
        L => format!("L {{ a: {}, b: {}, c: {}, d: {}, e: {} }}", v(&Num), v(&Byte), v(&Num), v(&S), v(&Num)),
        Tup(p) => format!("({})", p.iter().map(|t| v(t)).collect::<Vec<_>>().join(", ")),
        Arr(t, n) => format!("[{}]", (0..*n).map(|_| v(t)).collect::<Vec<_>>().join(", ")),
        _ => {
            let all = ways(t);
            let (form, types) = &all[r.below(all.len())];
            let with: Vec<String> = types.iter().map(|t| value(r, t, from, false)).collect();
            fill(form, &with)
        }
    }
}
/// One assignment to `place`, whose value is read in some way from what is there. `root` is
/// the variable around it, of type `around`.
fn assign(r: &mut Rng, place: &str, t: &Ty, (root, around): (&str, &Ty), turn: bool, body: &mut String) {
    let all = ways(t);
    let mut from = vec![];
    if turn && r.chance(15) { let _ = writeln!(body, " let r = &{place}; {place} = turn(r);"); return }
    if !all.is_empty() && r.chance(75) {
        // By references, copies, or the implicit way.
        let how = r.below(3);
        let subject = if how == 0 { place.to_string() } else { format!("&{place}") };
        let single = r.chance(30).then(|| r.below(all.len()));
        let _ = write!(body, " match {subject} {{");
        for (i, (form, types)) in all.iter().enumerate() {
            if single.is_some_and(|s| s != i) { continue }
            let names: Vec<String> = (0..types.len()).map(|k| format!("p{k}")).collect();
            let pattern = if how == 2 { format!("&{}", fill(form, &names.iter().map(|n| format!("ref {n}")).collect::<Vec<_>>())) } else { fill(form, &names) };
            let mut from = vec![];
            for (n, t) in names.iter().zip(types) { parts(n, &if how == 0 { n.clone() } else { format!("*{n}") }, t, &mut from) }
            let _ = write!(body, " {pattern} => {place} = {},", value(r, t, &from, true));
        }
        if single.is_some() { body.push_str(" _ => {}") }
        body.push_str(" }\n");
        return;
    }
    match r.below(5) {
        0 => { parts(place, place, t, &mut from); let _ = writeln!(body, " {place} = {};", value(r, t, &from, true)); }
        1 => { parts("r", "*r", t, &mut from); let _ = writeln!(body, " {place} = {{ let r = &{place}; {} }};", value(r, t, &from, true)); }
        2 if !root.is_empty() => { parts("r", "*r", around, &mut from); let _ = writeln!(body, " let r = &{root}; {place} = {};", value(r, t, &from, true)); }
        3 => {
            // Several references to parts of it.
            let mut all = vec![];
            parts(place, place, t, &mut all);
            for k in 0..3 { let (p, t) = &all[r.below(all.len())]; let _ = write!(body, " let r{k} = &{p};"); parts(&format!("r{k}"), &format!("*r{k}"), t, &mut from) }
            let _ = writeln!(body, " {place} = {};", value(r, t, &from, true));
        }
        _ => { parts("r", "*r", t, &mut from); let _ = writeln!(body, " let r = &{place}; {place} = {};", value(r, t, &from, true)); }
    }
}
/// The items and the body of one program.
fn program(r: &mut Rng, k: usize) -> (String, String) {
    let t = loop { let t = ty(r, 2); if t != Num && t != Byte { break t } };
    let start = |r: &mut Rng| value(r, &t, &[], false);
    let mut from = vec![];
    parts("r", "*r", &t, &mut from);
    let turn = format!("fn turn{k}(r: &{0}) -> {0} {{ {1} }}\n", name(&t), value(r, &t, &from, true));
    let mut b = String::new();
    let kind = r.below(7);
    let (a, c) = (start(r), start(r));
    let pair = Tup(vec![Num, t.clone()]);
    let two = Arr(Box::new(t.clone()), 2);
    let n = name(&t);
    let (place, root, around, shown) = match kind {
        0 | 1 => { let _ = writeln!(b, " let mut x: {n} = {a};"); ("x", "x", &t, "x") }
        2 => { let _ = writeln!(b, " let mut x: (i64, {n}) = (5, {a});"); ("x.1", "x", &pair, "x") }
        3 => { let _ = writeln!(b, " let mut x: [{n}; 2] = [{a}, {c}];"); ("x[1]", "x", &two, "x") }
        4 => { let _ = writeln!(b, " let mut x: Vec<{n}> = vec![{a}, {c}]; let i = x.len() - 1;"); ("x[i]", "x", &two, "x") }
        5 => { let _ = writeln!(b, " let mut x: {n} = {a}; let m = &mut x;"); ("*m", "", &t, "*m") }
        _ => { let _ = writeln!(b, " let mut x: Option<{n}> = Some({a}); let mut v: Vec<{n}> = vec![{c}];"); ("", "", &t, "x") }
    };
    for _ in 0..3 {
        if kind == 6 {
            // Methods that put a value somewhere.
            let _ = match r.below(4) {
                0 => writeln!(b, " if let Some(r) = &x {{ x = Some({}); }}", value(r, &t, &from, true)),
                1 => writeln!(b, " if let Some(r) = &x {{ let old = x.replace({}); println!(\"{{old:?}}\"); }}", value(r, &t, &from, true)),
                2 => writeln!(b, " if let Some(r) = &x {{ let new = x.insert({}); println!(\"{{new:?}}\"); }}", value(r, &t, &from, true)),
                _ => writeln!(b, " let r = &v[v.len() - 1]; v.push({}); let r = &v[0]; v.insert(1, {}); println!(\"{{v:?}}\");", value(r, &t, &from, true), value(r, &t, &from, true)),
            };
        } else { assign(r, place, &t, (root, around), true, &mut b) }
        let _ = writeln!(b, " println!(\"{{:?}}\", {shown});");
    }
    (turn, b.replace("turn(", &format!("turn{k}(")))
}

#[test]
fn values_are_complete_before_they_are_written() {
    let get = |name: &str, or: usize| std::env::var(name).ok().and_then(|n| n.parse().ok()).unwrap_or(or);
    let (count, seed) = (get("TOVI_CASES", 600), get("TOVI_SEED", 1));
    if !have_rustc() { return }
    let mut r = Rng(seed as u64);
    let list: Vec<(String, String)> = (0..count).map(|k| program(&mut r, k)).collect();
    let (mut runs, mut neither, mut wrong) = (vec![], 0, 0);
    for some in list.chunks(300) {
        let srcs: Vec<String> = some.iter().map(|(f, b)| format!("{ITEMS}{f}fn main() {{\n{b}}}\n")).collect();
        for ((src, their), one) in srcs.into_iter().zip(rustc_rejects(&some.iter().map(|(f, b)| format!("{ITEMS}{f}fn main() {{\n{b}}}\n")).collect::<Vec<_>>(), &temp_dir("places"))).zip(some) {
            match (compile(&src), their) {
                (Ok(_), None) => runs.push((src, one)),
                (Err(_), Some(_)) => neither += 1,
                (ours, their) => { wrong += 1; eprintln!("== rustc says {their:?}, we say {:?}\n{}", ours.err().map(|d| d[0].message.clone()), &src[ITEMS.len()..]) }
            }
        }
    }
    let srcs: Vec<String> = runs.iter().map(|r| r.0.clone()).collect();
    for (src, their) in srcs.iter().zip(srcs.chunks(300).flat_map(|s| rustc_run_all(&s.to_vec(), &temp_dir("places")))) {
        let ours = run(&compile(src).unwrap_or_else(|_| panic!("accepted before")), "main", 1_000_000);
        if ours != their { wrong += 1; eprintln!("== ours {ours:?}, rustc {their:?}\n{}", &src[ITEMS.len()..]) }
    }
    if let Ok(file) = std::env::var("TOVI_SAVE") {
        let mut s = ITEMS.to_string();
        for (i, (_, (f, b))) in runs.iter().enumerate() { let _ = write!(s, "{f}fn t{i}() {{\n{b}}}\n"); }
        let calls: String = (0..runs.len()).map(|i| format!(" println!(\"#{i}\"); t{i}();\n")).collect();
        std::fs::write(file, format!("{s}fn main() {{\n{calls}}}\n")).unwrap();
    }
    eprintln!("places: {} run by both, {neither} refused by both, {wrong} wrong", runs.len());
    assert!(wrong == 0 && runs.len() > count / 2);
}
