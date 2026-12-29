//! State machines and the like: numbers chosen by one branch and looked at by the next, states
//! that go around a loop in slots, and values that are looked at after it. PON_CASES, PON_SEED.
mod common;
use common::{End, compare, random::Rng, run_ir, stages};
use pon_ir::*;
use pon_opt::{Options, optimize, pass};
use pon_ssa::{Func, Op, Term as T};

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
fn best(src: &str) -> (Vec<IrFn>, Func) {
    let fns = front(src);
    let f = optimize(&fns[0], &|s| fns.iter().find(|f| f.sym == s), Options { overflow_checks: false, ..Options::default() }).func;
    (fns, f)
}
fn check(fns: &[IrFn], inputs: &[Vec<u64>]) {
    for passes in pass::ALL.iter().map(|p| p.0).chain([0, u32::MAX, !pass::THREAD, !pass::INLINE]) {
        for overflow_checks in [true, false] { compare(fns, fns[0].sym, inputs, Options { overflow_checks, passes }, 20_000).unwrap_or_else(|e| panic!("passes {passes:#x} checks {overflow_checks}: {e}")); }
    }
}
fn in_loops(f: &Func, is: impl Fn(&Op) -> bool) -> usize { f.blocks.iter().filter(|b| b.loop_depth > 0).flat_map(|b| &b.nodes).filter(|v| is(&f.node(**v).op)).count() }

const TYPES: [&str; 4] = ["u32", "u8", "bool", "u64"];

struct Gen { r: Rng, ways: Vec<Vec<usize>> }
impl Gen {
    /// A value of a type, perhaps of names bound with that type.
    fn value(&mut self, t: usize, names: &[(String, usize)]) -> String {
        let own: Vec<&(String, usize)> = names.iter().filter(|n| n.1 == t).collect();
        let k = self.r.below(9);
        if t == 2 { return if !own.is_empty() && k > 3 { format!("!{}", own[k % own.len()].0) } else { ["true", "false", "c > 51", "at % 2 == 0"][k % 4].into() } }
        let ty = TYPES[t];
        match k {
            0..=3 if !own.is_empty() => {
                let n = &own[self.r.below(own.len())].0;
                match k { 0 => n.clone(), 1 => format!("{n} + 1"), 2 => format!("{n}.wrapping_mul(31).wrapping_add(c as {ty})"), _ => format!("{n}.wrapping_sub(3)") }
            }
            4 => format!("c as {ty}"),
            5 => format!("at as {ty}"),
            6 => format!("n.a as {ty}"),
            _ => format!("{}", self.r.below(4)),
        }
    }
    fn state(&mut self, names: &[(String, usize)]) -> String {
        if self.r.one_in(6) { return "s".into() }
        let w = self.r.below(self.ways.len());
        self.way(w, names)
    }
    fn way(&mut self, w: usize, names: &[(String, usize)]) -> String {
        let fields: Vec<String> = self.ways[w].clone().into_iter().map(|t| self.value(t, names)).collect();
        if fields.is_empty() { format!("S::W{w}") } else { format!("S::W{w}({})", fields.join(", ")) }
    }
    /// A pattern for a way, and the names it binds.
    fn pattern(&mut self, w: usize, tag: &str) -> (String, Vec<(String, usize)>) {
        let mut names = vec![];
        let fields: Vec<String> = self.ways[w].clone().into_iter().enumerate().map(|(i, t)| match self.r.below(4) {
            0 => "_".into(),
            1 => if t == 2 { "true".into() } else { format!("{}", self.r.below(3)) },
            _ => { names.push((format!("{tag}{i}"), t)); format!("{tag}{i}") }
        }).collect();
        (if fields.is_empty() { format!("S::W{w}") } else { format!("S::W{w}({})", fields.join(", ")) }, names)
    }
    fn effect(&mut self) -> &'static str { ["", "", "n.a += 1; ", "n.b ^= at as u64; ", "n.b = n.b.max(at as u64); "][self.r.below(5)] }
    fn program(&mut self) -> String {
        let decl: Vec<String> = self.ways.iter().enumerate().map(|(i, w)| if w.is_empty() { format!("W{i}") } else { format!("W{i}({})", w.iter().map(|&t| TYPES[t]).collect::<Vec<_>>().join(", ")) }).collect();
        let mut arms = String::new();
        for _ in 0..self.r.below(8) + 2 {
            let w = self.r.below(self.ways.len());
            let (p, names) = self.pattern(w, "x");
            let c = ["_", "48", "49..=51", "48 | 50 | 53", "48..=49 | 52..=55", "_) if (c > 50", "b'5'"][self.r.below(7)];
            let (e, v) = (self.effect(), self.state(&names));
            arms += &format!("        ({p}, {c}) => {{ {e}{v} }}\n");
        }
        let (e, last) = (self.effect(), self.state(&[]));
        let looks: String = (0..self.ways.len()).map(|w| {
            let names: Vec<String> = (0..self.ways[w].len()).map(|i| format!("y{i}")).collect();
            let sum: String = names.iter().map(|n| format!(" ^ *{n} as u64")).collect();
            format!("        S::W{w}{} => {w}{sum},\n", if names.is_empty() { String::new() } else { format!("({})", names.join(", ")) })
        }).collect();
        let deep = self.r.one_in(3);
        let start = self.way(0, &[]).replace("n.a", "3").replace("at", "4").replace("c ", "5u8 ");
        let turn = ["s = step(s, c, at, &mut n);", "s = step(s, c, at, &mut n); if at == 5 { s = step(s, 52, at, &mut n); }",
            "let t = step(s, c, at, &mut n); if t == s { n.a += 7; } s = t;", "if let S::W1(..) = s { n.b += 3; } s = step(s, c, at, &mut n);", "s = match step(s, c, at, &mut n) { S::W0(..) => s, t => t };"][self.r.below(5)];
        let turn = if self.ways[1].is_empty() { turn.replace("W1(..)", "W1") } else { turn.into() };
        let turn = if self.ways[0].is_empty() { turn.replace("W0(..)", "W0") } else { turn };
        let after = ["", "s = step(s, 49, 9, &mut n);", "n.b ^= look(&s, 1); s = step(s, 50, 3, &mut n);"][self.r.below(3)];
        let (open, close) = if deep { ("for k in 0..3 { n.a ^= k;", format!("{after} }}")) } else { ("", after.into()) };
        format!("#[derive(Clone, Copy, PartialEq)]\nenum S {{ {} }}\nstruct N {{ a: u32, b: u64 }}
fn step(s: S, c: u8, at: usize, n: &mut N) -> S {{\n    match (s, c) {{\n{arms}        _ => {{ {e}{last} }}\n    }}\n}}
fn look(s: &S, d: u32) -> u64 {{\n    let x = match s {{\n{looks}    }};\n    if d > 0 {{ look(s, d - 1) * 3 + x }} else {{ x }}\n}}
fn f(seed: u64, len: usize) -> u64 {{
    let mut n = N {{ a: 0, b: 0 }};
    let mut s = {start};
    {open} for at in 0..len {{ let c = (seed >> (at % 16 * 4) & 7) as u8 + 48; {turn} }} {close}
    look(&s, 2) ^ n.a as u64 ^ n.b
}}\n", decl.join(", "))
    }
}

#[test]
fn random_machines() {
    let number = |name: &str, default: u64| std::env::var(name).ok().and_then(|s| s.parse().ok()).unwrap_or(default);
    let (cases, first) = (number("PON_CASES", if cfg!(debug_assertions) { 150 } else { 3000 }), number("PON_SEED", 1));
    let (mut done, mut returned, mut seen) = (0, 0, std::collections::BTreeMap::new());
    for seed in first..first + cases {
        let mut r = Rng(seed);
        let ways = (0..r.below(6) + 2).map(|_| (0..r.below(3)).map(|_| r.below(TYPES.len())).collect()).collect();
        let mut g = Gen { r, ways };
        let src = g.program();
        let fns = front(&src);
        let inputs: Vec<Vec<u64>> = (0..5).map(|_| vec![g.r.next(), g.r.below(24) as u64]).collect();
        for passes in [u32::MAX, pass::ALL[g.r.below(pass::ALL.len())].0, g.r.next() as u32, g.r.next() as u32 | pass::THREAD | pass::PROMOTE] {
            for overflow_checks in [true, false] {
                done += compare(&fns, fns[0].sym, &inputs, Options { overflow_checks, passes }, 20_000).unwrap_or_else(|e| panic!("seed {seed} passes {passes:#x} checks {overflow_checks}\n{src}\n{e}"));
            }
        }
        returned += inputs.iter().filter(|a| matches!(run_ir(&fns, fns[0].sym, a, true, 20_000).1, End::Value(_))).count();
        for s in stages(&fns[0], &fns, Options::default()).unwrap() { *seen.entry(s.0).or_insert(0) += 1 }
    }
    eprintln!("{cases} programs, {done} comparisons, {returned} of {} runs return; stages of f: {seen:?}", cases * 5);
    for s in ["thread", "tails", "lend"] { assert!(cases < 100 || seen.get(s).is_some_and(|n| *n > cases / 20), "{s} had nothing to do: {seen:?}") }
}

/// `while let Some(x) = v.pop()` asks once a turn whether anything is there.
#[test]
fn a_known_variant_is_not_asked_for() {
    let (fns, f) = best("fn f(n: u64) -> u64 { let mut v = vec![n, 2, 3]; let mut s = 0; while let Some(x) = v.pop() { s = s * 3 + x; if x > 40 { v.push(x / 2); } } s }");
    check(&fns, &[vec![0], vec![1000], vec![41]]);
    assert_eq!(in_loops(&f, |o| matches!(o, Op::Load { .. })), 1, "only the element is read\n{}", pon_opt::print(&f));
    assert!(f.blocks.iter().all(|b| b.params.iter().all(|p| f.ty(*p) != Ty::U8)), "no number for the variant is left\n{}", pon_opt::print(&f));
}

/// The ways of a `match` go back to the start of the loop themselves.
#[test]
fn arms_go_straight_back() {
    let (fns, f) = best("fn f(n: u64, m: u64) -> u64 { let mut s = m; for i in 0..n % 50 { match s % 4 { 0 => s = s / 2 * 7 + 9, 1 => s = s * 3 ^ i * 5, 2 => s = s / 9 * 5 ^ i, _ => s = s * s - 1 } } s }");
    check(&fns, &[vec![0, 1], vec![49, 12345], vec![30, 6]]);
    let back = f.blocks.iter().enumerate().filter(|(b, bl)| bl.term.edges().any(|e| e.to.0 as usize <= *b)).count();
    assert!(back > 2, "{}", pon_opt::print(&f));
}

/// A state that is only looked at after the loop is in no slot during it.
#[test]
fn a_state_is_in_registers() {
    let (fns, f) = best("#[derive(Clone, Copy)] enum S { A, B(u32), C { n: u64, x: bool }, D(u32, u32) }
fn step(s: S, c: u64) -> S { match s { S::A => S::B(c as u32), S::B(n) if n > 3 => S::C { n: 1, x: true }, S::B(n) => S::D(n, 1), S::C { n, x } => if x { S::C { n, x: false } } else { S::A }, S::D(a, b) => S::B(a + b) } }
fn look(s: &S, d: u32) -> u64 { if d > 0 { return look(s, d - 1) + 1; } match s { S::A => 1, S::B(n) => *n as u64, S::C { n, .. } => *n, S::D(a, b) => (*a ^ *b) as u64 } }
fn f(n: u64) -> u64 { let mut s = S::A; for i in 0..n { s = step(s, i % 7); } look(&s, 3) }");
    check(&fns, &(0..12).map(|n| vec![n]).collect::<Vec<_>>());
    assert_eq!(in_loops(&f, |o| matches!(o, Op::Load { .. } | Op::Store { .. } | Op::Copy { .. } | Op::Call { .. })), 0, "{}", pon_opt::print(&f));
}

/// The copy is only made where nobody writes to the slot or keeps its address.
#[test]
fn a_slot_that_is_changed_later() {
    let start = "#[derive(Clone, Copy)] enum S { A, B(u64), D(u32, u32, u32, u32, u32, u32) }\nfn turn(s: S, c: u64) -> S { match s { S::A => S::B(c), S::B(n) => S::D(n as u32, 1, 2, 3, 4, 5), S::D(a, ..) => S::B(a as u64 + 1) } }";
    for rest in [
        "fn set(s: &mut S, d: u64) { if d > 0 { set(s, d - 1); return; } *s = match *s { S::A => S::B(5), S::B(n) => S::B(n * 2), t => t } }
fn f(n: u64) -> u64 { let mut s = S::A; for i in 0..n { s = turn(s, i); } set(&mut s, 2); match s { S::A => 1, S::B(n) => n, S::D(a, ..) => a as u64 + 100 } }",
        "fn part(s: &S, d: u64) -> &S { if d > 0 { part(s, d - 1) } else { s } }
fn f(n: u64) -> u64 { let mut s = S::A; for i in 0..n { s = turn(s, i); } let r = part(&s, 2); match r { S::A => 1, S::B(n) => *n, S::D(a, ..) => *a as u64 + 100 } }",
    ] {
        let fns = front(&format!("{start}\n{rest}"));
        check(&fns, &(0..6).map(|n| vec![n]).collect::<Vec<_>>());
    }
}

/// x * 31 + y in two short steps, and `pow` that does not check anything in release.
#[test]
fn hashes_and_powers() {
    let (fns, f) = best("fn f(n: u64, x: u32) -> u32 { let mut h = x; for i in 0..n % 40 { h = h * 31 + i as u32; } h }");
    check(&fns, &[vec![0, 7], vec![39, 0x9000_0001], vec![5, 1]]);
    assert_eq!(in_loops(&f, |o| matches!(o, Op::Bin { op: BinOp::Mul, .. })), 0, "{}", pon_opt::print(&f));
    let (fns, f) = best("fn f(x: u32, n: u32) -> u32 { x.pow(n) }");
    compare(&fns, fns[0].sym, &[vec![3, 0], vec![3, 5], vec![0, 9], vec![10, 9], vec![10, 10]], Options::default(), 10_000).unwrap_or_else(|e| panic!("{e}"));
    assert!(!f.blocks.iter().any(|b| matches!(b.term, T::Panic { .. })), "{}", pon_opt::print(&f));
}

#[test]
fn ordered_groups() {
    let mut rng = Rng(4321567);
    for _ in 0..12 {
        let stride = 1 + rng.below(5);
        let src = format!("fn f(seed: u64, n: usize) -> f64 {{
            let mut a = [0.0; 160];
            for i in 0..160 {{ a[i] = (seed.wrapping_mul(i as u64 + 11) as i64) as f64 / 31.0; }}
            let mut s = 0.0;
            for i in 0..n {{ s += a[i] * a[i * {stride}]; }}
            s
        }}");
        let fns = front(&src);
        let o = Options { overflow_checks: false, ..Options::default() };
        assert!(stages(&fns[0], &fns, o).unwrap().iter().any(|s| s.0 == "group"));
        let inputs: Vec<_> = (0..16).map(|_| vec![rng.next(), rng.next() % 180]).collect();
        compare(&fns, fns[0].sym, &inputs, o, 20_000).unwrap();
    }
}

#[test]
fn overlapping_groups() {
    // Without reference promises the IR also allows partially overlapping
    // inputs. A forward copy by one must propagate the first element.
    let mut f = front("fn f(a: &mut [u32], b: &[u32]) {
        for i in 0..a.len() { a[i] = b[i]; }
    }").remove(0);
    f.promises.clear();
    let mut g = common::build::Fun::new(0, &[Ty::Usize, Ty::Usize], Ty::U32);
    let slot = g.slot(128, 4);
    let base = g.at(slot);
    for i in 0..32 {
        let x = g.c(Ty::U32, 3 + i * i);
        g.store(Ty::U32, base, i as i32 * 4, x);
    }
    let (a, b) = (g.arg(0), g.arg(1));
    let a = g.bin(BinOp::Add, Ty::Usize, base, a);
    let b = g.bin(BinOp::Add, Ty::Usize, base, b);
    let n = g.u(23);
    g.call(f.sym.0, &[a, n, b, n], Ty::Unit);
    let last = g.load(Ty::U32, a, 88);
    let caller = g.ret(Some(last));
    let opts = Options { overflow_checks: false, passes: !pass::INLINE };
    assert!(optimize(&f, &|_| None, opts).func.nodes.iter().any(|n| matches!(n.op, Op::Packet { .. })));
    let mut r = Rng(16371);
    let inputs: Vec<_> = (0..100).map(|_| vec![4 * (r.next() % 9), 4 * (r.next() % 9)]).collect();
    compare(&[caller, f], SymId(0), &inputs, opts, 10_000).unwrap();
}

#[test]
fn nested_inline() {
    let mut rng = Rng(74631);
    for _ in 0..8 {
        let mut src = String::from("fn mix(mut x: u32, y: u32) -> u32 {");
        for _ in 0..20 {
            src += &format!("x = (x ^ y).wrapping_mul({}).wrapping_add(y);", rng.next() as u32);
        }
        src += "x }
            fn f(mut seed: u32, n: u32) -> u32 {
                for i in 0..n { for j in 0..n { seed = mix(seed, i + j); } }
                seed
            }";
        let (fns, f) = best(&src);
        let inputs: Vec<_> = (0..12).map(|_| vec![rng.next() as u32 as u64, rng.next() % 7]).collect();
        compare(&fns, fns[0].sym, &inputs, Options { overflow_checks: false, ..Options::default() }, 50_000).unwrap();
        assert_eq!(in_loops(&f, |op| matches!(op, Op::Call { .. })), 0);
    }
}
