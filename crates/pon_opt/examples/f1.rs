// Random programs: an enum is copied whole out of a list, the list is written, then the copy is looked at with two tests in a row.
#[path = "../tests/common/mod.rs"] mod common;
use common::{compare, random::Rng};
use pon_ir::*;
use pon_opt::{Options, pass};

fn front(src: &str) -> Vec<IrFn> {
    let items = pon_front::scan(src).unwrap_or_else(|d| panic!("{d:?}\n{src}"));
    let mut sigs = pon_front::Sigs::new();
    for i in &items { let s = sigs.intern(&i.name); sigs.set(s, Some(i.sig.clone())) }
    let mut funcs = items.iter().filter(|i| i.is_fn()).map(|i| match pon_front::lower_fn(&src[i.start as usize..i.end as usize], i, &sigs) { Ok(l) => l.ir, Err(d) => panic!("{d:?}\n{src}") }).collect();
    pon_front::complete(&mut funcs, &sigs);
    let sym = sigs.lookup("f").unwrap().0;
    funcs.sort_by_key(|f| f.sym != sym);
    funcs
}
const E: &str = "#[derive(Clone, Copy, PartialEq)] enum V { I(i64), F(f64), U(u32), G(f32), P(f64, f64), N }
fn weigh(v: V) -> u64 { match v { V::I(x) => x as u64 ^ 5, V::F(y) => y.to_bits(), V::U(u) => u as u64 + 9, V::G(g) => g.to_bits() as u64 * 3, V::P(x, y) => x.to_bits() ^ y.to_bits().rotate_left(7), V::N => 77 } }
";
struct G { r: Rng }
impl G {
    fn pick(&mut self, l: &[&str]) -> String { l[self.r.below(l.len())].to_string() }
    fn value(&mut self) -> String { self.pick(&["V::I(n)", "V::I(n ^ 9)", "V::F(d)", "V::F(d + 1.0)", "V::U(n as u32 & 7)", "V::G(d as f32)", "V::P(d, 2.5)", "V::P(d * 0.5, d)", "V::N", "s", "t", "v[i % 4]", "v[(i + 1) % 4]", "v[3]"]) }
    fn test(&mut self, x: &str) -> String {
        let k = self.r.below(12);
        let c = self.r.below(9) as i64 - 2;
        match k {
            0 => format!("if let V::I(x) = {x} {{ if x > {c} {{ h += 3; }} }} "),
            1 => format!("if let V::U(u) = {x} {{ if u != {} {{ h ^= 5; }} }} ", self.r.below(4)),
            2 => format!("if let V::F(y) = {x} {{ if y < {c}.5 {{ h = h.wrapping_mul(7); }} }} "),
            3 => format!("h += match {x} {{ V::I(x) if x > {c} => 1, V::U(u) if u > 2 => 2, V::F(y) if y > 1.5 => 3, _ => 4 }}; "),
            4 => format!("let ok = match {x} {{ V::I(x) => x & 1 == 0, V::G(g) => g > 0.5, _ => {} }}; if ok {{ h += 11; }} ", ["true", "false"][self.r.below(2)]),
            5 => format!("if let V::P(x, y) = {x} {{ if x < y {{ h += 13; }} }} "),
            6 => format!("if matches!({x}, V::I(x) if x != {c}) {{ h ^= 17; }} "),
            7 => format!("if let V::P(x, y) = {x} {{ w[i % 4] = V::P(x + 1.0, y * 2.0); }} "),
            8 => format!("if let V::I(x) = {x} {{ if x > {c} && n > 1 {{ n = x & 15; }} }} "),
            9 => format!("if let V::G(g) = {x} {{ if g > 0.25 {{ d = g as f64; }} }} "),
            10 => format!("h = (h ^ weigh({x})).wrapping_mul(31); "),
            _ => format!("if {x} == {} {{ h += 19; }} ", self.value()),
        }
    }
    fn line(&mut self, deep: usize) -> String {
        match self.r.below(if deep == 0 { 8 } else { 10 }) {
            0 | 1 => { let v = self.value(); format!("{} = {v}; ", self.pick(&["s", "t", "v[i % 4]", "v[(i + 2) % 4]", "v[0]", "w[i % 4]", "w[1]"])) }
            2 => { let (a, b) = (self.pick(&["v[i % 4]", "v[(i + 1) % 4]", "w[i % 4]", "v[n as usize & 3]", "w[3]"]), self.value()); let x = self.pick(&["s", "t"]); format!("{x} = {a}; {} = {b}; {}", self.pick(&["v[i % 4]", "v[(i + 1) % 4]", "w[i % 4]", "v[2]"]), self.test(&x)) }
            3..7 => { let x = self.pick(&["s", "t", "v[i % 4]", "w[(i + 1) % 4]", "s", "t"]); self.test(&x) }
            7 => "w = v; ".into(),
            8 => { let a = self.block(deep - 1); format!("for i in 0..{} {{ {a}}} ", self.r.below(4) + 1) }
            _ => { let (a, b) = (self.block(deep - 1), self.block(deep - 1)); format!("if {} {{ {a}}} else {{ {b}}} ", self.pick(&["n % 2 == 0", "d > 1.5", "i & 1 == 0", "s == t", "matches!(s, V::N)"])) }
        }
    }
    fn block(&mut self, deep: usize) -> String { (0..self.r.below(3) + 1 + deep).map(|_| self.line(deep)).collect() }
}
fn main() {
    let number = |name: &str, default: u64| std::env::var(name).ok().and_then(|s| s.parse().ok()).unwrap_or(default);
    let (cases, first) = (number("CASES", 300), number("SEED", 1));
    let mut bad = 0;
    for seed in first..first + cases {
        let mut g = G { r: Rng(seed ^ 0x51F3) };
        let body = g.block(2);
        let src = format!("{E}fn f(a: u64, m: usize) -> u64 {{
    let (mut n, mut d, mut h) = (a as i64 >> 20, (a & 1023) as f64 * 0.25, 7u64);
    let mut v = [V::I(n), V::F(d), V::N, V::U(a as u32)]; let mut w = [V::G(1.5), V::P(d, 0.5), V::N, V::I(3)]; let mut s = v[a as usize & 3]; let mut t = V::F(1.5);
    for i in 0..m {{ {body}}}
    for x in v {{ h = h.wrapping_mul(31) ^ weigh(x); }} for x in w {{ h = h.wrapping_mul(33) ^ weigh(x); }}
    h ^ weigh(s) ^ weigh(t).rotate_left(9) ^ n as u64 ^ d.to_bits()
}}\n");
        let fns = front(&src);
        let inputs: Vec<Vec<u64>> = (0..6).map(|k| vec![g.r.next() >> (k * 7), g.r.below(6) as u64]).collect();
        for passes in [u32::MAX, g.r.next() as u32 | pass::PROMOTE | pass::SIMPLIFY | pass::CLEAN, !pass::SELECT, !pass::PROMOTE, !pass::THREAD] {
            for overflow_checks in [true, false] {
                if let Err(e) = compare(&fns, fns[0].sym, &inputs, Options { overflow_checks, passes }, 50_000) {
                    bad += 1;
                    let head: String = e.lines().take(3).collect::<Vec<_>>().join(" / ");
                    println!("seed {seed} passes {passes:#x} checks {overflow_checks}: {head}");
                    if bad <= 3 { std::fs::write(format!("/tmp/f1-{seed}-{passes:x}.txt"), format!("{src}\n{e}")).unwrap(); }
                    break
                }
            }
        }
    }
    println!("{cases} programs from {first}, {bad} complaints");
}
