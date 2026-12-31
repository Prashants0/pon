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
    for expr in ["b[i]", "(b[i] + a[i]) ^ (b[i] - a[i])"] {
        overlapping(expr);
    }
}

fn overlapping(expr: &str) {
    let mut f = front(&format!("fn f(a: &mut [u32], b: &[u32]) {{
        for i in 0..a.len() {{ a[i] = {expr}; }}
    }}")).remove(0);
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
    assert!(optimize(&f, &|_| None, opts).func.nodes.iter().any(|n| matches!(n.op, Op::Packet { .. } | Op::Vector { .. })));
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

#[test]
fn counters_in_step() {
    let mut rng = Rng(798145);
    for _ in 0..80 {
        let a = rng.below(5) + 1;
        let b = if rng.one_in(2) { a } else { rng.below(6) };
        let y = if rng.one_in(3) { "other" } else { "start" };
        let extra = if rng.one_in(4) { "if i == 3 { x += 1; continue; }" } else { "" };
        let src = format!("fn f(start: u8, other: u8, n: usize) -> u8 {{
            let mut x = start; let mut y = {y}; let mut z = 0u8;
            for i in 0..n {{
                {extra}
                x += {a}; y += {b}; z ^= x ^ y;
            }}
            z ^ x ^ y
        }}");
        let fs = front(&src);
        for overflow_checks in [true, false] {
            compare(&fs, fs[0].sym, &[vec![0, 3, 7], vec![247, 247, 11], vec![255, 0, 1]],
                Options { overflow_checks, ..Options::default() }, 20000).unwrap_or_else(|e| panic!("{src}\n{e}"));
        }
    }
}

#[test]
fn inner_loop_after_setup() {
    let mut rng = Rng(37591);
    for _ in 0..12 {
        let body = (0..13).map(|_| format!("x = x.wrapping_mul(3) ^ {}; ", rng.below(100))).collect::<String>();
        let setup = "x = prepare(x); ".repeat(18 + rng.below(5));
        let add = rng.below(127);
        let src = format!("fn prepare(mut x: u32) -> u32 {{ {body} x }}
            fn advance(x: &mut u32, i: u32) {{ *x = (*x ^ i).wrapping_mul(7).wrapping_add({add}).wrapping_mul(9) ^ (i + 2) ^ (*x >> 5); }}
            fn f(mut x: u32, n: u32) -> u32 {{
                {setup}
                for i in 0..n {{ for j in 0..n {{ advance(&mut x, i ^ j); }} }}
                x
            }}");
        let (fs, f) = best(&src);
        assert_eq!(in_loops(&f, |op| matches!(op, Op::Call { .. })), 0);
        compare(&fs, fs[0].sym, &[vec![1, 4], vec![33, 0], vec![12345, 3]],
            Options { overflow_checks: false, ..Options::default() }, 20000).unwrap();
    }
}

#[test]
fn iterator_sums() {
    let mut rng = Rng(39145);
    let o = Options { overflow_checks: false, passes: !pass::ROTATE };
    for _ in 0..24 {
        let offset = 1 + rng.below(5);
        let factor = 3 + rng.below(113);
        let condition = if rng.one_in(2) { "i < n" } else { "!(i >= n)" };
        let src = format!("fn f(seed: usize, n: usize) -> usize {{
            let mut a = [0usize; 64];
            for j in 0..64 {{ a[j] = seed.wrapping_mul(j + {factor}); }}
            let mut s = seed;
            let mut i = 0usize;
            while {condition} {{
                s += (a[i] ^ a[i+{offset}]) + i;
                i += 1;
            }}
            s
        }}");
        let fs = front(&src);
        let stages = stages(&fs[0], &fs, o).unwrap();
        assert!(stages.iter().any(|s| s.0 == "group"), "{}", pon_opt::print(&stages.last().unwrap().1));
        let inputs: Vec<_> = (0..=18).chain([58, 64, 65]).map(|n| vec![rng.next(), n]).collect();
        compare(&fs, fs[0].sym, &inputs, o, 20_000).unwrap();
    }
}

#[test]
fn loop_callee_in_a_loop() {
    let body = "x = (x ^ i).wrapping_mul(31).wrapping_add(j);".repeat(14);
    let (fns, f) = best(&format!("fn mix(mut x: u32, j: u32) -> u32 {{
        for i in 0..j {{ {body} }} x
    }}
    fn f(mut x: u32, n: u32) -> u32 {{
        for j in 0..n {{ x = mix(x, j); }} x
    }}"));
    assert_eq!(in_loops(&f, |op| matches!(op, Op::Call { .. })), 0);
    check(&fns, &[vec![0, 0], vec![u32::MAX as u64, 5]]);
}

#[test]
fn short_loops_keep_their_exits() {
    let inputs = (0..=10).map(|n| vec![n]).collect::<Vec<_>>();
    for turns in 0..=8 {
        for body in [
            "for i in 0..N { s += a[i]; }",
            "for i in 0..N { if i == n { break; } if i == 2 { continue; } s += a[i]; }",
            "for i in 0..N { for j in 0..3 { s += a[i] ^ a[j]; } }",
            "let mut i = 0; while i < N { s += a[i]; i += 3; }",
            "for i in 0..N { s += a[i + n]; }",
        ] {
            let (fns, f) = best(&format!("fn f(n: usize) -> usize {{
                let a = [n, 3, 7, 9, 11, 13, 17, 19]; let mut s = 0;
                {} s
            }}", body.replace('N', &format!("{turns}usize"))));
            check(&fns, &inputs);
            if body == "for i in 0..N { s += a[i]; }" {
                assert_eq!(in_loops(&f, |_| true), 0, "{}", pon_opt::print(&f));
            }
        }
    }
    // At 254 the increment wraps to zero in release, and panics with checks.
    let fns = front("fn f(n: usize) -> usize {
        let a = [n, 3, 5, 7]; let mut i = 250u8; let mut s = 0;
        while i < 255 { s += a[(i % 4) as usize]; if i < 10 { break; } i += 2; }
        s
    }");
    check(&fns, &inputs);
}

#[test]
fn filtered_wrapping_sum() {
    let fs = front("fn f(seed: usize, n: usize) -> usize {
        let mut a = [0usize; 64];
        for i in 0..64 { a[i] = i.wrapping_mul(seed); }
        let mut s = seed;
        for i in 0..n {
            let x = a[i] * 7 + seed;
            s += if x % 5 == 1 { x } else { 0 };
        }
        s
    }");
    let o = Options { overflow_checks: false, ..Options::default() };
    let inputs = (0..=65).map(|n| vec![u64::MAX - n, n]).collect::<Vec<_>>();
    compare(&fs, fs[0].sym, &inputs, o, 20_000).unwrap();
    assert!(stages(&fs[0], &fs, o).unwrap().iter().any(|s| s.0 == "group"));
}

#[test]
fn table_byte_after_boolean_array_is_not_a_boolean() {
    let fs = front("const T: ([bool; 2], u8) = ([true, false], 42);
        fn two() -> usize { 2 }
        fn f(flag: bool) -> bool { if flag { T.0[two()] } else { false } }");
    check(&fs, &[vec![0], vec![1]]);
}

#[test]
fn loop_budget_does_not_pay_for_later_straight_line_calls() {
    // More than even the budget of a function that runs often pays for.
    let calls = "x = mix(x, n);".repeat(200);
    let body = "x = x.wrapping_mul(31) ^ n;".repeat(10);
    let fs = front(&format!("fn mix(mut x: u32, n: u32) -> u32 {{ {body} x }}
        fn spin(mut x: u32, n: u32) -> u32 {{ for i in 0..n {{ x ^= i; }} x }}
        fn f(mut x: u32, n: u32) -> u32 {{
            for _ in 0..n {{ x = spin(x, n); }}
            {calls}
            for i in 0..n {{ for j in 0..n {{ x = mix(x, i ^ j); }} }}
            x
        }}"));
    let stages = stages(&fs[0], &fs, Options { overflow_checks: false, ..Options::default() }).unwrap();
    let calls = stages[0].1.nodes.iter().filter(|n| matches!(n.op, Op::Call { .. })).count();
    assert!(calls > 30, "only {calls} calls left");
    // The exhausted ordinary budget must not prevent inlining a helper
    // on the inner loop's hot path.
    assert_eq!(in_loops(&stages.last().unwrap().1, |op| matches!(op, Op::Call { .. })), 0);
}

#[test]
fn complete_chunks_before_a_partial_tail() {
    let o = Options { overflow_checks: false, ..Options::default() };
    let inputs: Vec<_> = (0..=41).map(|n| vec![u64::MAX - n, n]).collect();
    for step in [2, 3, 5, 7] {
        let fs = front(&format!("fn f(seed: usize, n: usize) -> usize {{
            let mut a = [0usize; 40];
            for i in 0..40 {{ a[i] = i * seed; }}
            let mut s = seed;
            for w in a[..n].chunks({step}) {{ s += w[0] ^ seed; }}
            s
        }}"));
        compare(&fs, fs[0].sym, &inputs, o, 20_000).unwrap();
        assert!(stages(&fs[0], &fs, o).unwrap().iter().any(|s| s.0 == "group"));
    }
}

#[test]
fn short_sums_take_eight_elements() {
    for t in ["i8", "u8", "i16", "u16", "i32", "u32", "i64", "u64", "usize"] {
        let src = format!("fn f(a: &[{t}], k: {t}) -> {t} {{
            let mut s = 0 as {t};
            for x in a {{ s = s.wrapping_add(*x ^ k); }}
            s
        }}");
        let (_, f) = best(&src);
        assert!(f.nodes.iter().any(|n| matches!(n.op, Op::Vector { bytes, lane, .. } if bytes as u32 == lane.size() * 8)), "{src}");
    }
}

#[test]
fn omit_unreachable_vector_steps() {
    for n in [8, 15, 16, 17] {
        let (_, f) = best(&format!("fn f(a: &mut [u32; {n}], k: u32) {{
            for i in 0..{n} {{ a[i] = (a[i] ^ k) + k; }}
        }}"));
        assert_eq!(f.nodes.iter().any(|n| matches!(n.op, Op::Vector { .. })), n > 16);
    }
}

#[test]
fn zipped_slices_stop_at_the_shorter_input() {
    let opts = Options { overflow_checks: false, ..Options::default() };
    let lengths = [0, 1, 7, 8, 9, 15, 16, 17, 31, 32, 33, 65];
    let inputs = lengths.iter().flat_map(|&x| lengths.map(|y| vec![x, y])).collect::<Vec<_>>();
    for body in [
        "for (x, y) in a[..m].iter_mut().zip(&b[..n]) { *x = *x + (*y ^ 77); }
         let mut s = 0u32; for x in a { s = s * 17 + x; } s",
        "a[..m].iter().zip(&b[..n]).map(|(x, y)| *x ^ *y).sum::<u32>()",
    ] {
        let fs = front(&format!("fn f(m: usize, n: usize) -> u32 {{
            let mut a = [0u32; 65]; let mut b = [0u32; 65];
            for i in 0..65 {{ a[i] = i as u32; b[i] = (i * 13) as u32; }}
            {body}
        }}"));
        compare(&fs, fs[0].sym, &inputs, opts, 30_000).unwrap();
        let f = optimize(&fs[0], &|s| fs.iter().find(|f| f.sym == s), opts).func;
        assert!(f.nodes.iter().any(|n| matches!(n.op, Op::Vector { .. })), "{}", pon_opt::print(&f));
    }
}

#[test]
fn two_results_of_one_loop() {
    let opts = Options { overflow_checks: false, ..Options::default() };
    let inputs = (0..=11).chain([15, 16, 17, 40]).flat_map(|n| [1, u64::MAX / 7].map(|m| vec![n, m])).collect::<Vec<_>>();
    for body in ["x += *b as u32; y += x;", "x ^= *b as u32; y = y.wrapping_add(x >> 3);", "x += *b as u32; if *b as u32 > y { y = *b as u32; }"] {
        let fs = front(&format!("fn f(n: usize, m: u64) -> u64 {{
            let mut a = [0u8; 40];
            for i in 0..40 {{ a[i] = (m >> (i % 50)) as u8; }}
            let mut x = 1u32; let mut y = m as u32 & 255;
            for b in &a[..n] {{ {body} }}
            x as u64 * 5 + y as u64
        }}"));
        compare(&fs, fs[0].sym, &inputs, opts, 30_000).unwrap();
        assert!(stages(&fs[0], &fs, opts).unwrap().iter().any(|s| s.0 == "group"), "{body}");
    }
}

/// A list grows by the items from one place on: where they are read and where they are written, two counters say.
#[test]
fn lists_filled_from_anywhere() {
    let opts = Options { overflow_checks: false, ..Options::default() };
    let inputs = (0..20u64).chain([26, 33, 40]).map(|n| vec![n / 3, n, n * 5 % 7]).collect::<Vec<_>>();
    let mut rng = Rng(5521);
    for t in ["u8", "i16", "u32", "u64"] {
        for (items, vector) in [("a[p..n].iter().map(|x| (x << 3) + (x >> 1))", t != "u8"),("a[p..n].iter().map(|x| x ^ k)", true), ("a[p..n].iter().zip(&a[p / 2..]).map(|(x, y)| (x + y) ^ k)", false),
            ("a[p..n].iter().rev().map(|x| x ^ k)", false), ("(p..n).map(|x| x as T ^ k)", false), ("a[p..n].iter().take(9).copied()", false)] {
            let fs = front(&format!("fn f(p: usize, n: usize, had: usize) -> u64 {{
                let k = {} as T;
                let mut a = [0 as T; 40];
                for i in 0..40 {{ a[i] = (i * 13) as T; }}
                let mut list: Vec<T> = (0..had).map(|x| x as T).collect();
                list.extend({items});
                let all: Vec<T> = list[had / 2..].iter().map(|x| x + k).collect();
                let mut s = (list.len() * 1000 + all.len()) as u64;
                for x in list {{ s = s * 31 + x as u64; }}
                for x in all {{ s = s * 31 + x as u64; }}
                s
            }}", 1 + rng.below(99)).replace('T', t));
            for passes in [u32::MAX, !pass::INLINE] { compare(&fs, fs[0].sym, &inputs, Options { passes, ..opts }, 90_000).unwrap_or_else(|e| panic!("{t} {items} {passes:#x}: {e}")); }
            let get = |s| fs.iter().find(|f| f.sym == s);
            let packets = fs.iter().any(|f| optimize(f, &get, opts).func.nodes.iter().any(|n| matches!(n.op, Op::Vector { store: true, .. } | Op::Packet { kind: pon_ssa::Packet::Copy, .. })));
            assert!(packets || !vector, "{t} {items}");
        }
    }
}

/// What no vector can do is written two items at a time, and a range needs no counter next to that of the list.
#[test]
fn lists_filled_two_at_a_time() {
    let opts = Options { overflow_checks: false, ..Options::default() };
    let starts = [0, 5, (1 << 31) - 9, (1 << 32) - 21, (1 << 63) - 9, u64::MAX - 20];
    let inputs: Vec<_> = starts.iter().flat_map(|&from| [0, 1, 2, 3, 4, 7, 20].map(|n| vec![from, n])).collect();
    for t in ["u32", "i32", "u64", "i64"] {
        for item in ["(x ^ 5).wrapping_mul(97) >> 3", "if x & 3 == 1 { x } else { 7 }", "x / 3"] {
            let fs = front(&format!("fn f(p: u64, n: u64) -> u64 {{
                let from = p as {t};
                let mut out = [0u16; 24];
                let mut at = 0;
                let mut x = from;
                while x < from.wrapping_add(n as {t}) {{ out[at] = ({item}) as u16; at += 1; x = x.wrapping_add(1); }}
                let mut s = at as u64;
                for y in out {{ s = s * 31 + y as u64; }}
                s
            }}"));
            compare(&fs, fs[0].sym, &inputs, opts, 30_000).unwrap_or_else(|e| panic!("{t} {item}: {e}"));
            let fs = front(&format!("fn f(p: usize, n: usize) -> usize {{
                let from = p as {t};
                let list: Vec<u16> = (from..from.wrapping_add(n as {t})).map(|x| ({item}) as u16).collect();
                let mut s = list.len();
                for y in list {{ s = s * 31 + y as usize; }}
                s
            }}"));
            for passes in [u32::MAX, !pass::INLINE] { compare(&fs, fs[0].sym, &inputs, Options { passes, ..opts }, 30_000).unwrap_or_else(|e| panic!("{t} {item} {passes:#x}: {e}")); }
            let (get, most) = (|s| fs.iter().find(|f| f.sym == s), |f: &Func| f.blocks.iter().filter(|b| b.loop_depth > 0).map(|b| b.nodes.iter().filter(|&&v| matches!(f.node(v).op, Op::Store { .. })).count()).max());
            // The division of 64 bits is no work for two in a turn.
            assert!(fs.iter().any(|f| most(&optimize(f, &get, opts).func) == Some(2)) || t.ends_with("64") && item == "x / 3", "{t} {item}");
        }
    }
}

#[test]
fn indexed_sums_use_full_and_half_groups() {
    let opts = Options { overflow_checks: false, ..Options::default() };
    let inputs = (0..=66).flat_map(|n| [0, 17, u64::MAX].map(|m| vec![n, m])).collect::<Vec<_>>();
    for body in [
        "a[..n].iter().zip(a[..n].iter()).enumerate().map(|(i,(x,y))| (*x + i) ^ (*y + m)).sum::<usize>()",
        "a[..n].iter().enumerate().map(|(i,x)| (*x + i) ^ m).sum::<usize>()",
    ] {
        let fs = front(&format!("fn f(n: usize, m: usize) -> usize {{
            let mut a = [0usize; 65];
            for i in 0..65 {{ a[i] = i * 13 + m; }}
            {body}
        }}"));
        compare(&fs, fs[0].sym, &inputs, opts, 30_000).unwrap();
        let f = optimize(&fs[0], &|s| fs.iter().find(|f| f.sym == s), opts).func;
        for width in [64, 128] {
            assert!(f.nodes.iter().any(|n| matches!(n.op, Op::Vector { bytes, .. } if bytes == width)), "{}", pon_opt::print(&f));
        }
    }
}

/// Loops of `while let` over places that the turn before found, in each other, with everything that can leave them.
struct Walks { r: Rng, loops: usize, room: usize }
impl Walks {
    fn cond(&mut self, p: &str) -> String {
        let k = self.r.below(9);
        [format!("{p}.0 % 3 == 1"), format!("{p}.0 > {}", self.r.below(64)), "n.b & 4 == 0".into(), "at0.is_none()".into(), "at1.is_some()".into(),
            format!("v[{p}.0 as usize % 5] > 1"), format!("next({p}, 1, 0).is_some()"), "n.a % 5 == 2".into(), "go".into()][k].clone()
    }
    fn place(&mut self, p: &str) -> String {
        let d = |r: &mut Rng| r.below(5) as i32 - 2;
        match self.r.below(12) {
            0..7 => format!("next({p}, {}, {})", d(&mut self.r), d(&mut self.r)),
            7 => "None".into(),
            8 => format!("Some({p})"),
            9 => "at1".into(),
            10 => { let c = self.cond(p); let a = self.place(p); format!("if {c} {{ {a} }} else {{ None }}") }
            _ => { let c = self.cond(p); let (a, b) = (self.place(p), self.place(p)); format!("if {c} {{ {a} }} else {{ {b} }}") }
        }
    }
    fn line(&mut self, p: &str, open: &mut Vec<usize>) -> String {
        self.room = self.room.saturating_sub(1);
        match self.r.below(if self.room == 0 { 11 } else { 14 }) {
            0..4 => { let (i, v) = (self.r.below(3), self.place(p)); format!("at{i} = {v};") }
            4 => format!("n.b = n.b * 31 + {p}.0 as u64;"),
            5 => "n.b ^= n.b >> 7; go = !go;".into(),
            // Both may panic.
            6 => format!("n.b = n.b.wrapping_add(v[{p}.0 as usize % 6] as u64);"),
            7 => "n.c -= 1;".into(),
            8 | 9 if !open.is_empty() => {
                let c = self.cond(p);
                let l = open[self.r.below(open.len())];
                let how = if self.r.one_in(2) { "continue" } else { "break" };
                let a = if self.r.one_in(2) { let v = self.place(p); format!("at{l} = {v}; ") } else { String::new() };
                format!("if {c} {{ {a}{how} 'l{l}; }}")
            }
            10 => { let c = self.cond(p); format!("if {c} {{ return n.b ^ 5; }}") }
            11 => { let c = self.cond(p); let (a, b) = (self.line(p, open), self.line(p, open)); format!("if {c} {{ {a} }} else {{ {b} }}") }
            _ if self.loops < 3 => {
                let i = self.loops;
                self.loops += 1;
                open.push(i);
                let own = format!("p{i}");
                let lines: Vec<String> = (0..self.r.below(4) + 1).map(|_| self.line(&own, open)).collect();
                open.pop();
                let last = if self.r.one_in(5) { String::new() } else { let v = self.place(&own); format!("at{i} = {v};") };
                let head = match self.r.below(6) { 0 => format!("while let (Some({own}), true) = (at{i}, go)"), 1 => format!("while let Some({own}) = at{i} && n.b % 7 != 3"), _ => format!("while let Some({own}) = at{i}") };
                format!("\n'l{i}: {head} {{ n.a += 1; if n.a > 60 {{ return n.b; }} {} {last} }}\n", lines.join(" "))
            }
            _ => format!("n.a += {p}.0 as u32 & 1;"),
        }
    }
    fn program(&mut self) -> String {
        let mut body = String::new();
        while self.loops < 1 || self.r.one_in(2) && self.room > 0 { let l = self.line("q", &mut vec![]); body += &l; body.push(' ') }
        format!("#[derive(Clone, Copy)] struct P(u8);\nstruct N {{ a: u32, b: u64, c: u32 }}
fn next(p: P, dx: i8, dy: i8) -> Option<P> {{ let x = (p.0 & 7) as i8 + dx; let y = (p.0 >> 3) as i8 + dy; if x >= 0 && x < 8 && y >= 0 && y < 8 {{ Some(P((y * 8 + x) as u8)) }} else {{ None }} }}
fn f(a: u64, b: u64) -> u64 {{
    let v = [a as u8, b as u8, 3, 1, 0]; let q = P(a as u8 & 63); let mut n = N {{ a: 0, b: b >> 8 & 15, c: a as u32 & 7 }}; let mut go = b & 1 == 1;
    let mut at0 = Some(q); let mut at1 = next(q, 1, 0); let mut at2 = if go {{ None }} else {{ Some(P(9)) }};
    {body}
    n.b * 8 + at0.is_some() as u64 + at1.is_some() as u64 * 2 + at2.is_some() as u64 * 4 + n.a as u64 * 1000 + n.c as u64
}}\n")
    }
}
#[test]
fn random_walks() {
    let number = |name: &str, default: u64| std::env::var(name).ok().and_then(|s| s.parse().ok()).unwrap_or(default);
    let (cases, first) = (number("PON_CASES", if cfg!(debug_assertions) { 200 } else { 4000 }), number("PON_SEED", 1));
    let (mut returned, mut threaded) = (0, 0);
    for seed in first..first + cases {
        let mut g = Walks { r: Rng(seed ^ 0x5A5A), loops: 0, room: 9 };
        let src = g.program();
        let fns = front(&src);
        let inputs: Vec<Vec<u64>> = (0..6).map(|_| vec![g.r.next() >> 7, g.r.next() >> 9]).collect();
        for passes in [u32::MAX, g.r.next() as u32 | pass::THREAD | pass::PROMOTE, !pass::SELECT] {
            for overflow_checks in [true, false] {
                compare(&fns, fns[0].sym, &inputs, Options { overflow_checks, passes }, 20_000).unwrap_or_else(|e| panic!("seed {seed} passes {passes:#x} checks {overflow_checks}\n{src}\n{e}"));
            }
        }
        returned += inputs.iter().filter(|a| matches!(run_ir(&fns, fns[0].sym, a, true, 20_000).1, End::Value(_))).count() as u64;
        threaded += stages(&fns[0], &fns, Options::default()).unwrap().iter().any(|s| s.0 == "thread") as u64;
    }
    eprintln!("{cases} programs, {returned} of {} runs return, {threaded} threaded", cases * 6);
    assert!(threaded > cases / 2 && returned > cases && returned < cases * 6);
}

/// The turn before knows whether there is another: a place is one number, and no turn asks for the variant again.
#[test]
fn a_walk_goes_straight_to_the_next_turn() {
    let (fns, f) = best("struct P(u8);\nfn next(p: P, d: u8) -> Option<P> { let x = (p.0 & 7) + d; if x < 8 { Some(P(p.0 & 56 | x)) } else { None } }
fn f(a: u64, d: u64) -> u64 { let mut n = 0; let mut at = next(P(a as u8), 1); while let Some(p) = at { if p.0 as u64 == d { return n + 100; } n += p.0 as u64; at = next(p, 1 + d as u8 % 2); } n }");
    check(&fns, &[vec![0, 200], vec![9, 12], vec![7, 1], vec![200, 3]]);
    assert_eq!(in_loops(&f, |o| matches!(o, Op::Select { .. })), 0, "{}", pon_opt::print(&f));
    assert_eq!(f.blocks.iter().filter(|b| b.loop_depth > 0 && matches!(b.term, T::Branch { .. })).count(), 2, "{}", pon_opt::print(&f));
}

/// Copies of structs in a list that are looked at behind tests, while the list changes in between: by writes, calls, in loops,
/// and with indexes that may be outside.
struct Reads { r: Rng, names: usize }
impl Reads {
    fn test(&mut self, p: usize) -> String {
        let (k, n) = (self.r.below(6), self.r.below(5));
        [format!("p{p}.a == {n}"), format!("p{p}.b > {n}"), format!("p{p}.c < 0"), format!("p{p}.d"), format!("p{p}.a == {n} && p{p}.b != {n}"), format!("(p{p}.b as u8 == p{p}.a || p{p}.d)")][k].clone()
    }
    fn change(&mut self) -> String {
        let (i, n) = (self.index(), self.r.below(9));
        [format!("v[{i}].b += {n};"), format!("v[{i}].a ^= {n} & 7;"), format!("touch(v, {n});"), format!("v[{i}].c = s as i64 - {n};"), format!("let t = v[{i}]; v[{n} % 4] = t;"), format!("s = s % 777 * 3 + weigh(v);"), String::new()][self.r.below(7)].clone()
    }
    fn index(&mut self) -> String { ["0", "1", "i & 3", "(i + 1) & 3", "i", "(s & 3) as usize"][self.r.below(6)].into() }
    fn uses(&mut self, p: usize) -> String { [format!("s = s % 999 * 31 + p{p}.b as u64;"), format!("s ^= (p{p}.c & 0xFFFF) as u64;"), format!("s += p{p}.a as u64;"), format!("if p{p}.d {{ s += 1; }}"), format!("s += weigh(&[p{p}, p{p}, v[0], v[1]]);")][self.r.below(5)].clone() }
    fn block(&mut self, deep: usize, inside: &[usize]) -> String {
        let mut out = String::new();
        let mut names = inside.to_vec();
        for _ in 0..1 + self.r.below(3) {
            if names.is_empty() || self.r.one_in(2) { let (n, i) = (self.names, self.index()); self.names += 1; names.push(n); out += &format!("let p{n} = v[{i}]; "); }
            if self.r.one_in(3) { out += &self.change(); out.push(' ') }
            let p = names[self.r.below(names.len())];
            let q = names[self.r.below(names.len())];
            if deep == 0 || self.r.one_in(4) { out += &self.uses(p); out.push(' '); continue }
            let test = self.test(p);
            let first = if self.r.one_in(3) { self.change() } else { String::new() };
            let (yes, no) = (self.block(deep - 1, &names), if self.r.one_in(2) { self.block(deep - 1, &names) } else { self.uses(q) });
            let u = self.uses(q);
            out += &if self.r.one_in(4) { format!("for i in 0..3usize {{ {first} if {test} {{ {yes} }} else {{ {no} }} }} ") } else { format!("if {test} {{ {first} {u} {yes} }} else {{ {no} }} ") };
        }
        out
    }
}
#[test]
fn random_late_reads() {
    let number = |name: &str, default: u64| std::env::var(name).ok().and_then(|s| s.parse().ok()).unwrap_or(default);
    let (cases, first) = (number("PON_CASES", if cfg!(debug_assertions) { 200 } else { 4000 }), number("PON_SEED", 1));
    let (mut returned, mut moved) = (0, 0);
    for seed in first..first + cases {
        let mut g = Reads { r: Rng(seed ^ 0xA7E), names: 0 };
        let body = g.block(2, &[]);
        let src = format!("#[derive(Clone, Copy)] struct P {{ a: u8, d: bool, b: u32, c: i64 }}
fn weigh(v: &[P; 4]) -> u64 {{ let mut n = 0; for p in v {{ n = n * 7 + p.a as u64 + p.b as u64 * 3 + (p.c & 255) as u64 ^ p.d as u64; }} n }}
fn touch(v: &mut [P; 4], n: u32) {{ v[n as usize % 4].b ^= n; v[0].d = !v[0].d; v[1].a = v[2].a; }}
fn f(x: u64, i: usize) -> u64 {{
    let mut list = [P {{ a: x as u8 & 7, d: x & 8 == 0, b: (x >> 4) as u32 & 7, c: x as i64 >> 40 }}, P {{ a: 1, d: true, b: 2, c: -3 }}, P {{ a: 2, d: false, b: 3, c: 4 }}, P {{ a: (x >> 9) as u8 & 3, d: true, b: 1, c: 0 }}];
    let v = &mut list; let mut s = x >> 50;
    {body}
    s ^ weigh(v)
}}\n");
        let fns = front(&src);
        let inputs: Vec<Vec<u64>> = (0..6).map(|k| vec![g.r.next() >> (k * 5), g.r.below(5) as u64]).collect();
        for passes in [u32::MAX, g.r.next() as u32 | pass::LATE, !pass::PROMOTE, !pass::SELECT & !pass::INLINE] {
            for overflow_checks in [true, false] {
                compare(&fns, fns[0].sym, &inputs, Options { overflow_checks, passes }, 20_000).unwrap_or_else(|e| panic!("seed {seed} passes {passes:#x} checks {overflow_checks}\n{src}\n{e}"));
            }
        }
        returned += inputs.iter().filter(|a| matches!(run_ir(&fns, fns[0].sym, a, true, 20_000).1, End::Value(_))).count() as u64;
        moved += [!pass::PROMOTE, u32::MAX].iter().any(|&passes| stages(&fns[0], &fns, Options { overflow_checks: false, passes }).unwrap().iter().any(|s| s.0 == "late")) as u64;
    }
    eprintln!("{cases} programs, {returned} of {} runs return, reads moved in {moved}", cases * 6);
    assert!(moved > cases / 5 && returned > cases * 3 && returned < cases * 6);
}

/// The second number of a copied struct is read only if the first one fits, unless there is a write before that.
#[test]
fn a_read_waits_for_its_test() {
    for (between, late) in [("", true), ("v[2].b = 5;", false), ("touch(v);", false)] {
        let (fns, f) = best(&format!("#[derive(Clone, Copy)] struct P {{ a: u8, b: u32 }}\nfn touch(v: &mut [P]) {{ v[1].b = v[0].b + 1; }}
fn g(v: &mut [P], i: usize, a: u8) -> u32 {{ let p = v[i]; {between} if p.a == a {{ p.b * 3 }} else {{ 7 }} }}
fn f(i: usize, a: u64) -> u64 {{ let mut v = [P {{ a: 1, b: 2 }}, P {{ a: 3, b: 4 }}, P {{ a: 5, b: 6 }}]; g(&mut v, i, a as u8) as u64 }}"));
        check(&fns, &[vec![0, 1], vec![1, 3], vec![2, 5], vec![2, 9], vec![3, 0]]);
        let _ = f;
        let g = fns.iter().find(|f| f.param_count == 4 || f.param_count == 3 && f.ret == Ty::U32).expect("g");
        let g = optimize(g, &|s| fns.iter().find(|f| f.sym == s), Options { overflow_checks: false, ..Options::default() }).func;
        let first = g.blocks.iter().position(|b| b.nodes.iter().any(|v| matches!(g.node(*v).op, Op::Load { .. }) && g.ty(*v) == Ty::U32));
        let asked = g.blocks.iter().position(|b| b.nodes.iter().any(|v| matches!(g.node(*v).op, Op::Load { .. }) && g.ty(*v) == Ty::U8));
        assert_eq!(first > asked, late, "{between}\n{}", pon_opt::print(&g));
    }
}

/// A list of two known numbers is asked without a loop, also where the last turn is known by `i == 0`.
#[test]
fn two_known_numbers_need_no_loop() {
    let (fns, f) = best("fn any(list: &[u8], x: u8) -> bool { for k in list { if *k == x { return true; } } false }
fn f(a: u64, n: u64) -> u64 { let mut hits = 0; let mut at = a; while at < 90 { if at % 3 == 1 { if any(&[2, 4], (at % 7) as u8) { hits += at; } else { return hits; } } at += n + 1; } hits }");
    check(&fns, &[vec![0, 0], vec![4, 6], vec![1, 2], vec![100, 1], vec![16, 20]]);
    assert_eq!(in_loops(&f, |o| matches!(o, Op::Load { .. })), 0, "{}", pon_opt::print(&f));
}

/// Numbers and decimals in one place, that go around loops and through functions, are looked at by their variant or by all of it.
struct Mixed { r: Rng, room: usize, /** Another value, perhaps in a list. */ other: &'static str }
impl Mixed {
    fn number(&mut self, x: &str) -> String { [format!("{x} + 3"), format!("{x} ^ n"), format!("{x} >> 1"), "n".into(), "n & 7".into(), format!("({x} as f64) as i64 - 1")][self.r.below(6)].clone() }
    fn decimal(&mut self, x: &str) -> String { [format!("{x} * 0.5"), format!("{x} + 1.0"), "d".into(), "n as f64".into(), format!("{x} - d"), format!("f64::from_bits({x}.to_bits() ^ 1)")][self.r.below(6)].clone() }
    fn value(&mut self) -> String {
        let v = ["s", "t", self.other][self.r.below(3)];
        match self.r.below(11) {
            0 => { let x = self.number("n"); format!("V::I({x})") }
            1 | 2 => { let x = self.decimal("d"); format!("V::F({x})") }
            3 => "V::N".into(),
            4 => format!("V::U(n as u32 & {})", self.r.below(9)),
            5 => format!("V::G(d as f32)"),
            6 | 7 => format!("add({v}, {})", ["s", "t", self.other][self.r.below(3)]),
            _ => v.into(),
        }
    }
    fn arm(&mut self, kind: usize) -> String {
        let (k, x) = [("I", "x"), ("F", "y"), ("U", "u"), ("G", "g")][kind];
        let to = match kind {
            0 => { let x = self.number("x"); if self.r.one_in(3) { format!("V::F(({x}) as f64)") } else { format!("V::I({x})") } }
            1 => { let y = self.decimal("y"); if self.r.one_in(3) { format!("V::I(({y}) as i64)") } else { format!("V::F({y})") } }
            2 => "V::I(u as i64 * 3)".into(),
            _ => "V::F(g as f64)".into(),
        };
        let guard = if self.r.one_in(3) { [" if n > 5", " if x > 0", " if d < 2.0"][if kind == 0 { self.r.below(3) } else { self.r.below(2) * 2 }] } else { "" };
        format!("V::{k}({x}){guard} => {to}, ")
    }
    fn line(&mut self, deep: usize) -> String {
        self.room = self.room.saturating_sub(1);
        let to = ["s", "t"][self.r.below(2)];
        match self.r.below(if deep == 0 || self.room == 0 { 9 } else { 12 }) {
            0 | 1 => { let v = self.value(); format!("{to} = {v}; ") }
            2..5 => { let (a, b) = (self.r.below(4), self.r.below(4)); let (a, b) = (self.arm(a), self.arm(b)); let last = ["s", "t", "V::N", "V::F(d)", "V::I(n)"][self.r.below(5)]; format!("{to} = match {} {{ {a}{b}_ => {last} }}; ", ["s", "t", self.other][self.r.below(3)]) }
            5 if self.other == "v[i % 4]" => format!("v[{}] = {to}; ", ["i % 4", "0", "3"][self.r.below(3)]),
            5 | 6 => format!("h = (h ^ weigh({to})).wrapping_mul(31); "),
            7 => format!("if let V::F(y) = {to} {{ d = y; }} "),
            8 => format!("if let V::I(x) = {to} {{ n = x; }} "),
            9 => { let (a, b) = (self.block(deep - 1), self.block(deep - 1)); format!("if {} {{ {a}}} else {{ {b}}} ", ["n % 2 == 0", "d > 1.5", "matches!(s, V::F(_))", "i & 1 == 0", "s == t"][self.r.below(5)]) }
            _ => { let a = self.block(deep - 1); format!("for i in 0..{} {{ {a}{}}} ", self.r.below(4) + 1, ["", "", "if matches!(t, V::N) { break; } ", "if n == 3 { continue; } "][self.r.below(4)]) }
        }
    }
    fn block(&mut self, deep: usize) -> String { (0..self.r.below(3) + 1 + deep).map(|_| self.line(deep)).collect() }
}

const MIXED: &str = "#[derive(Clone, Copy, PartialEq)] enum V { I(i64), F(f64), U(u32), G(f32), N }
fn weigh(v: V) -> u64 { match v { V::I(x) => x as u64 ^ 5, V::F(y) => y.to_bits(), V::U(u) => u as u64 + 9, V::G(g) => g.to_bits() as u64 * 3, V::N => 77 } }
fn add(a: V, b: V) -> V { match (a, b) { (V::I(x), V::I(y)) => V::I(x.wrapping_add(y)), (V::F(x), V::F(y)) => V::F(x + y), (V::I(x), V::F(y)) | (V::F(y), V::I(x)) => V::F(x as f64 + y), (V::N, b) => b, _ => V::N } }
";

/// Every bit of what is in the variants stays what it was.
#[test]
fn random_mixed_values() {
    let number = |name: &str, default: u64| std::env::var(name).ok().and_then(|s| s.parse().ok()).unwrap_or(default);
    let (cases, first) = (number("PON_CASES", if cfg!(debug_assertions) { 200 } else { 4000 }), number("PON_SEED", 1));
    let mut returned = 0;
    for seed in first..first + cases {
        let mut g = Mixed { r: Rng(seed ^ 0x3E5), room: 14, other: "v[i % 4]" };
        // Values that are in registers all the time, or that come out of a list.
        let list = g.r.one_in(3);
        if !list { g.other = ["V::F(d)", "V::I(n)", "u"][g.r.below(3)] }
        let first = if list { "v[a as usize & 3]" } else { "if a & 1 == 0 { V::I(n) } else { V::F(d) }" };
        let body = g.block(2);
        let src = format!("{MIXED}fn f(a: u64, m: usize) -> u64 {{
    let (mut n, mut d, mut h) = (a as i64 >> 20, (a & 1023) as f64 * 0.25, 7u64);
    let mut v = [V::I(n), V::F(d), V::N, V::U(a as u32)]; let mut s = {first}; let mut t = V::F(1.5); let u = if a & 2 == 0 {{ V::F(d) }} else {{ V::I(n) }};
    for i in 0..m {{ {body}}}
    for x in v {{ h = h.wrapping_mul(31) ^ weigh(x); }}
    h ^ weigh(s) ^ weigh(t).rotate_left(9) ^ n as u64 ^ d.to_bits()
}}\n");
        let fns = front(&src);
        let inputs: Vec<Vec<u64>> = (0..6).map(|k| vec![g.r.next() >> (k * 7), g.r.below(6) as u64]).collect();
        for passes in [u32::MAX, g.r.next() as u32 | pass::PROMOTE | pass::SIMPLIFY | pass::CLEAN, !pass::SELECT, !pass::PROMOTE] {
            for overflow_checks in [true, false] {
                compare(&fns, fns[0].sym, &inputs, Options { overflow_checks, passes }, 50_000).unwrap_or_else(|e| panic!("seed {seed} passes {passes:#x} checks {overflow_checks}\n{src}\n{e}"));
            }
        }
        returned += inputs.iter().filter(|a| matches!(run_ir(&fns, fns[0].sym, a, true, 50_000).1, End::Value(_))).count() as u64;
    }
    eprintln!("{cases} programs, {returned} of {} runs return", cases * 6);
    assert!(returned > cases * 3);
}

/// A side that `select` does not choose may be a part of a variant that is not there. The judge took the result for unset too,
/// and also `false & x` with such an `x`.
#[test]
fn what_is_not_chosen_may_be_unset() {
    for (body, input) in [
        ("for i in 0..4 { if let V::F(y) = t { d = y; } t = V::F(d + 1.0); } for i in 0..4 { t = V::I(n >> 1); if d > 1.5 { t = match s { V::G(g) if d < 2.0 => V::F(g as f64), V::U(u) => V::I(u as i64 * 3), _ => V::F(d) }; if let V::F(y) = s { d = y; } } else { t = V::U(n as u32 & 8); t = match s { V::U(u) => V::I(u as i64 * 3), _ => V::N }; } t = V::U(n as u32 & 6); } t = match v[i % 4] { V::U(u) if d < 2.0 => V::I(u as i64 * 3), V::U(u) => V::I(u as i64 * 3), _ => s };", [121135263031083106, 2]),
        ("t = match t { V::I(x) => V::I(x + 3), V::G(g) => V::F(g as f64), _ => t }; s = V::U(n as u32 & 0); s = add(v[i % 4], v[i % 4]); for i in 0..3 { if let V::I(x) = s { n = x; } v[3] = t; s = match s { V::I(x) => V::I(n), V::U(u) => V::I(u as i64 * 3), _ => V::I(n) }; } if matches!(s, V::F(_)) { for i in 0..1 { if let V::I(x) = t { n = x; } } s = match s { V::I(x) if d < 2.0 => V::F((x ^ n) as f64), V::F(y) => V::I((n as f64) as i64), _ => V::F(d) }; t = match v[i % 4] { V::I(x) => V::I(n), _ => s }; } else { t = match s { V::U(u) => V::I(u as i64 * 3), _ => V::I(n) }; s = v[i % 4]; }", [5324839240209107457, 3]),
        // Two tests in a row become `t is F & y > 1.5`, where `y` is a part of a variant that is not there.
        ("for j in 0..4 { if let V::F(y) = t { if y > 1.5 { d = y; } } t = V::F(d + 1.0); } for j in 0..4 { t = V::I(n >> 1); if d > 1.5 { if let V::F(y) = s { if y != 2.0 { d = y; } } } else { t = V::U(n as u32 & 8); } t = V::U(n as u32 & 6); } t = match v[i % 4] { V::U(u) if d < 2.0 => V::I(u as i64 * 3), _ => s };", [121135263031083106, 2]),
    ] {
        let fns = front(&format!("{MIXED}fn f(a: u64, m: usize) -> u64 {{
    let (mut n, mut d, mut h) = (a as i64 >> 20, (a & 1023) as f64 * 0.25, 7u64);
    let mut v = [V::I(n), V::F(d), V::N, V::U(a as u32)]; let mut s = v[a as usize & 3]; let mut t = V::F(1.5);
    for i in 0..m {{ {body} }}
    for x in v {{ h = h.wrapping_mul(31) ^ weigh(x); }}
    h ^ weigh(s) ^ weigh(t).rotate_left(9) ^ n as u64 ^ d.to_bits()
}}"));
        check(&fns, &[input.to_vec(), vec![input[0], 0], vec![1, 3], vec![2, 1]]);
    }
}

/// Divisions behind a test of what they divide by. Whatever becomes of the branch, they may not happen without it.
struct Guarded { r: Rng, ty: &'static str }
impl Guarded {
    fn number(&mut self) -> String {
        let k = self.r.below(20) + 1;
        ["x".into(), "y".into(), "a".into(), "v[i % 4]".into(), format!("{k}"), format!("x.wrapping_add({k})"), format!("a ^ {k}"), format!("(i as {} & 7)", self.ty)][self.r.below(8)].clone()
    }
    /// What to divide by, often 0, and a test that says it is not (and not -1, if there is such a number).
    fn by(&mut self) -> (String, String) {
        let ty = self.ty;
        let d = ["b".into(), "(b & 3)".into(), format!("b.wrapping_sub(i as {ty})"), "v[i % 4]".into(), "y".into(), format!("(i as {ty} & 3)")][self.r.below(6)].clone();
        let k = self.r.below(3) + 1;
        let sure = if ty.starts_with('i') { [format!("{d} > 0"), format!("{d} > {k}"), format!("{d} < -1"), format!("{d} != 0 && {d} != -1")][self.r.below(4)].clone() }
            else { [format!("{d} != 0"), format!("{d} > {k}"), format!("{d} >= {k}"), format!("0 < {d}")][self.r.below(4)].clone() };
        let more = ["a > 9".into(), "x != y".into(), "i % 2 == 0".into(), format!("y < {}", self.number())][self.r.below(4)].clone();
        (d, match self.r.below(5) { 0 => format!("{sure} && {more}"), 1 => format!("{more} && {sure}"), _ => sure })
    }
    fn line(&mut self) -> String {
        let (n, other, (d, sure)) = (self.number(), self.number(), self.by());
        let q = format!("({n}) {} {d}", ["/", "%"][self.r.below(2)]);
        let q = [q.clone(), q.clone(), format!("({q}).wrapping_add(x)"), format!("({q}) ^ {other}")][self.r.below(4)].clone();
        let to = ["x", "y", "v[i % 4]", "v[1]"][self.r.below(4)];
        match self.r.below(8) {
            0..3 => format!("if {sure} {{ {to} = {q}; }} "),
            3 | 4 => format!("{to} = if {sure} {{ {q} }} else {{ {other} }}; "),
            5 => format!("if !({sure}) {{ {to} = {other}; }} else {{ {to} = {q}; }} "),
            6 => format!("if {sure} {{ let q = {q}; if q > y {{ {to} = q; }} }} "),
            _ => format!("if {sure} && {q} > {other} {{ {to} = {other}; }} "),
        }
    }
}
#[test]
fn random_guarded_divisions() {
    let number = |name: &str, default: u64| std::env::var(name).ok().and_then(|s| s.parse().ok()).unwrap_or(default);
    let (cases, first) = (number("PON_CASES", if cfg!(debug_assertions) { 200 } else { 4000 }), number("PON_SEED", 1));
    let mut behind = 0;
    for seed in first..first + cases {
        let mut g = Guarded { r: Rng(seed ^ 0xD17), ty: "" };
        g.ty = g.r.pick(&["u8", "u16", "u32", "u64", "usize", "i8", "i32", "i64"]);
        let body: String = (0..g.r.below(3) + 1).map(|_| g.line()).collect();
        let last = { let (n, (d, sure)) = (g.number(), g.by()); format!("if {sure} {{ ({n}) / {d} }} else {{ y }}") };
        // Without a loop too, where both sides may return at once.
        let looped = if g.r.one_in(4) { body } else { format!("for i in 0..m {{ {body}}}") };
        let ty = g.ty;
        let src = format!("fn f(a: {ty}, b: {ty}, m: usize) -> u64 {{
    let (mut x, mut y, mut v, i) = (a, b & 15, [b, a, 0, 3], m);
    {looped}
    let last = {last};
    let mut h = last as u64 ^ (x as u64).rotate_left(9) ^ (y as u64).rotate_left(21); for z in v {{ h = h.wrapping_mul(31) ^ z as u64; }} h
}}\n");
        let fns = front(&src);
        let mask = match ty { "u8" | "i8" => 0xFF, "u16" => 0xFFFF, "u32" | "i32" => 0xFFFF_FFFF, _ => !0 };
        let inputs: Vec<Vec<u64>> = (0..6).map(|k| vec![g.r.next() >> (k * 9) & mask, [0, 1, 2, 3, !0, g.r.next()][k] & mask, g.r.below(6) as u64]).collect();
        for passes in [u32::MAX, g.r.next() as u32 | pass::PROMOTE | pass::SIMPLIFY | pass::RANGES | pass::SELECT, !pass::SELECT] {
            for overflow_checks in [true, false] {
                compare(&fns, fns[0].sym, &inputs, Options { overflow_checks, passes }, 20_000).unwrap_or_else(|e| panic!("seed {seed} passes {passes:#x} checks {overflow_checks}\n{src}\n{e}"));
            }
        }
        // Is there one that `select` has to leave where it is?
        let f = optimize(&fns[0], &|s| fns.iter().find(|f| f.sym == s), Options { overflow_checks: false, ..Options::default() }).func;
        behind += f.blocks.iter().skip(1).flat_map(|b| &b.nodes).any(|v| matches!(f.node(*v).op, Op::DivUnchecked { .. } | Op::RemUnchecked { .. })) as u64;
    }
    eprintln!("{behind} of {cases} programs divide without a check in a block of its own");
    assert!(behind > cases / 2);
}
