//! The same operation on several numbers at once. PON_CASES, PON_SEED.
mod common;
use common::{compare, random::Rng, run_ir, run_ssa};
use pon_ir::*;
use pon_opt::{Options, Use, optimize_in_program_for, pass};
use pon_ssa::{Func, Op};
use std::collections::HashMap;

fn front(src: &str) -> (Vec<IrFn>, SymId) {
    let items = pon_front::scan(src).unwrap_or_else(|d| panic!("{d:?}\n{src}"));
    let mut sigs = pon_front::Sigs::new();
    for i in &items { let s = sigs.intern(&i.name); sigs.set(s, Some(i.sig.clone())) }
    let mut funcs = items.iter().filter(|i| i.is_fn()).map(|i| match pon_front::lower_fn(&src[i.start as usize..i.end as usize], i, &sigs) { Ok(l) => l.ir, Err(d) => panic!("{d:?}\n{src}") }).collect();
    pon_front::complete(&mut funcs, &sigs);
    (funcs, sigs.intern("work"))
}
/// The function `work` on ARM64 and on x86-64, after the first one gave the right answers with it.
fn best(src: &str, inputs: &[Vec<u64>]) -> [Func; 2] {
    let (fns, work) = front(src);
    // Without inlining, so that it stays apart.
    let o = Options { overflow_checks: false, passes: !pass::INLINE };
    for o in [o, Options { passes: u32::MAX, ..o }, Options { passes: pass::PAIRS, ..o }] { compare(&fns, fns[0].sym, inputs, o, 50_000).unwrap_or_else(|e| panic!("{e}\n{src}")); }
    [Platform::LinuxArm64, Platform::LinuxX64].map(|p| {
        let map: HashMap<SymId, Func> = fns.iter().map(|f| (f.sym, optimize_in_program_for(f, &|s| fns.iter().find(|f| f.sym == s), &|_| Use::default(), o, p).func)).collect();
        for f in map.values() { pon_ssa::verify::verify(f).unwrap_or_else(|e| panic!("{e}\n{src}\n{}", pon_opt::print(f))); }
        for a in inputs {
            let (want, got) = (run_ir(&fns, fns[0].sym, a, false, 50_000), run_ssa(&map, fns[0].sym, a, 400_000, &HashMap::new()));
            assert_eq!((&want.0, &want.1), (&got.0, &got.1), "{a:?}\n{src}\n{}", map.values().map(pon_opt::print).collect::<String>());
        }
        map[&work].clone()
    })
}
fn nodes(f: &Func) -> impl Iterator<Item = &pon_ssa::Node> { f.blocks.iter().flat_map(|b| &b.nodes).map(|v| f.node(*v)) }
/// (operations on two or four numbers, on single ones, values put together, taken out)
fn count(f: &Func) -> (usize, usize, usize, usize) {
    println!("{}", pon_opt::print(f));
    let does = |o: &Op| matches!(o, Op::Bin { .. } | Op::Neg { .. } | Op::Float { .. });
    (
        nodes(f).filter(|n| does(&n.op) && n.ty.is_vector()).count(),
        nodes(f).filter(|n| does(&n.op) && n.ty.is_float() && !n.ty.is_vector()).count(),
        nodes(f).filter(|n| matches!(n.op, Op::Join { .. })).count(),
        nodes(f).filter(|n| matches!(n.op, Op::Half { .. })).count(),
    )
}
/// `body` works on three arrays; all of their numbers and what it returns are compared.
fn arrays(ty: &str, body: &str) -> [(usize, usize, usize, usize); 2] {
    // The sign of what is no number is nobody's business.
    let table = |k: f64| (0..16).map(|i| format!("{:.2}{ty}", i as f64 * k + 0.25)).collect::<Vec<_>>().join(", ");
    let (p, q) = (table(0.5), table(-1.75));
    let src = format!("
const P: [{ty}; 16] = [{p}];
const Q: [{ty}; 16] = [{q}];
fn main_(s: u64) -> u64 {{
    let mut a = [0.0{ty}; 16]; let mut b = [0.0{ty}; 16]; let mut c = [0.0{ty}; 16];
    let mut i = 0usize;
    while i < 16 {{ a[i] = ((s >> i) % 97) as {ty} * 0.37 - 5.0; b[i] = ((s >> (i + 7)) % 31) as {ty} * 1.1 + 0.3; c[i] = i as {ty}; i += 1; }}
    let r = work(&mut a, &mut b, &mut c, (s % 16) as usize, 0.1);
    let mut h = bits(r);
    i = 0;
    while i < 16 {{ h = h.wrapping_mul(31).wrapping_add(bits(a[i])).wrapping_mul(17).wrapping_add(bits(c[i])); i += 1; }}
    h
}}
fn bits(x: {ty}) -> u64 {{ if x != x {{ 1 }} else {{ x.to_bits() as u64 }} }}
fn work(a: &mut [{ty}; 16], b: &mut [{ty}; 16], c: &mut [{ty}; 16], i: usize, t: {ty}) -> {ty} {{ {body} }}
");
    best(&src, &[vec![0], vec![1], vec![0x1234_5678_9abc_def0], vec![u64::MAX], vec![987_654_321_123]]).map(|f| count(&f))
}

#[test]
fn stores_one_after_the_other() {
    // Three numbers: two at once and one alone. What is only read here may just have been written number by number, and is
    // put together from two loads.
    let step = "a[0] += b[0] * t; a[1] += b[1] * t; a[2] += b[2] * t; 0.0";
    assert_eq!(arrays("f64", step), [(2, 2, 2, 0); 2]);
    assert_eq!(arrays("f32", step), [(2, 2, 2, 0); 2]);
    // Four, in any order, and with the operands the other way round
    let step = "a[4] = b[4] * t + a[4]; a[7] += b[7] * t; a[5] += t * b[5]; a[6] = b[6] * t + a[6]; 0.0";
    assert_eq!(arrays("f64", step), [(4, 0, 3, 0); 2]);
    assert_eq!(arrays("f32", step), [(2, 0, 5, 0); 2]);
    // All operations
    let step = "a[0] = -((b[0] - t).sqrt() / b[2]); a[1] = -((b[1] - t).sqrt() / b[3]); 0.0";
    assert_eq!(arrays("f64", step), [(4, 0, 3, 0); 2]);
    // An index
    let step = "let i = i % 8; c[i] = a[i] * b[i]; c[i + 1] = a[i + 1] * b[i + 1]; 0.0";
    assert_eq!(arrays("f64", step).map(|c| (c.0, c.1)), [(1, 0); 2]);
}

#[test]
fn numbers_needed_alone() {
    // A distance, and then something with its parts
    let step = "let x = a[0] - b[0]; let y = a[1] - b[1]; let z = a[2] - b[2];
        let m = t / (x * x + y * y + z * z).sqrt(); a[3] = m; b[3] = m;
        c[0] -= x * m; c[1] -= y * m; c[2] -= z * m; m";
    // ARM64 adds the two squares and multiplies with `m` without more, so that this is worth it as well.
    assert_eq!(arrays("f64", step), [(4, 8, 1, 2), (3, 10, 1, 2)]);
    // It is not worth it
    assert_eq!(arrays("f64", "a[0] * b[3] + a[5] * b[1]").map(|c| c.0), [0; 2]);
    assert_eq!(arrays("f64", "let x = a[0] * t; let y = a[1] * t; x / y").map(|c| c.0), [0; 2]);
}

#[test]
fn not_at_once() {
    // The second needs the first.
    assert_eq!(arrays("f64", "a[0] = b[0] * t + 1.0; a[1] = a[0] * t + 1.0; 0.0").map(|c| c.0), [0; 2]);
    // What stands between may be the same place, and a sum stays in its order.
    arrays("f64", "a[0] = b[0] * t + 1.0; a[i] = 7.0; a[1] = a[i] * t + 1.0; 0.0");
    arrays("f64", "a[0] = b[0] * t + 1.0; let x = a[i]; a[1] = x * t + 1.0; 0.0");
    arrays("f64", "a[i] = b[0] * t + 1.0; a[1] = b[1] * t + 1.0; a[0] = b[2] * t + 1.0; 0.0");
    arrays("f64", "a[0] + a[1] + a[2] + a[3] + b[0] + b[1] + b[2] + b[3]");
    arrays("f32", "a[0] * b[0] + a[1] * b[1] + a[2] * b[2] + a[3] * b[3]");
}

/// Numbers of two constant tables are not next to each other, whatever their indexes are.
#[test]
fn two_tables() {
    let from = |x: &str, y: &str| arrays("f64", &format!("if i < 12 {{ a[0] = ({x}[i] * t + 1.5) * t - 0.5; a[1] = ({y}[i + 1] * t + 1.5) * t - 0.5; }} a[2]"));
    for c in from("P", "P") { assert!(c.0 > 0) }
    // The answers are compared in `arrays`.
    from("P", "Q");
    from("Q", "P");
}
#[test]
fn matrices() {
    // Rows of a product: each element of the first one times a row of the second one
    let mut body = String::new();
    for i in 0..4 { for j in 0..4 { body += &format!("c[{}] = {}; ", i * 4 + j, (0..4).map(|k| format!("a[{}] * b[{}]", i * 4 + k, k * 4 + j)).collect::<Vec<_>>().join(" + ")) } }
    body += "0.0";
    // 4 rows of 7 operations, of two numbers each or of four. x86-64 has to copy each factor to both lanes, and with that and
    // the loads of single numbers two at once save nothing.
    assert_eq!(arrays("f64", &body).map(|c| (c.0, c.1)), [(56, 0), (0, 112)]);
    assert_eq!(arrays("f32", &body).map(|c| (c.0, c.1)), [(28, 0); 2]);
}

/// Random straight pieces of code with groups of similar statements, not all of which can be done at once.
#[test]
fn random_pieces() {
    let number = |name: &str, or: u64| std::env::var(name).ok().and_then(|s| s.parse().ok()).unwrap_or(or);
    let (first, cases) = (number("PON_SEED", 1), number("PON_CASES", if cfg!(debug_assertions) { 150 } else { 600 }));
    let (mut vectors, mut fours) = (0, 0);
    for seed in first..first + cases {
        let mut r = Rng(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1);
        let ty = if r.one_in(2) { "f64" } else { "f32" };
        let mut body = String::new();
        let mut vars = 0;
        for _ in 0..1 + r.below(5) {
            // One shape, for lanes 0..n
            let n = r.pick(&[2, 2, 3, 4, 4]);
            let shape = shape(&mut r, 3, vars);
            let base = r.below(12);
            let kind = r.below(4);
            for k in 0..n {
                let mut e = shape.replace("#", &k.to_string());
                while e.contains('@') { e = e.replacen('@', if r.one_in(4) { "Q" } else { "P" }, 1) }
                if r.one_in(12) { e = shape_of_lane(&mut r, vars) }
                body += &match kind {
                    0 | 1 => { let to = if r.one_in(9) { "c" } else { "a" }; format!("{to}[{}] = {e}; ", base + k) },
                    2 => format!("c[(i + {k}) % 16] = {e}; "),
                    _ => { vars += 1; format!("let v{} = {e}; ", vars - 1) }
                };
                if r.one_in(15) { body += r.pick(&["a[i] = t; ", "c[i] += 1.0; ", "if a[i] > t { c[0] = b[i]; } ", "a[(i + 1) % 16] = b[i / 2]; "]) }
            }
        }
        body += &shape_of_lane(&mut r, vars);
        for c in arrays(ty, &body) { vectors += c.0; fours += (ty == "f32" && c.0 > 0) as usize }
    }
    println!("{vectors} operations on several numbers, {fours} of f32");
    assert!(cases < 100 || vectors as u64 > cases && fours > 0);
}
/// An expression in which `#` is the number of the lane.
fn shape(r: &mut Rng, depth: usize, vars: usize) -> String {
    if depth == 0 || r.one_in(5) {
        return match r.below(9) {
            0 | 1 => format!("a[{} + #]", r.below(12)),
            2 | 3 => format!("b[{} + #]", r.below(12)),
            4 => format!("b[(# * {}) % 16]", r.below(6)),
            5 if vars > 4 => format!("v{}", r.below(vars)),
            6 => "a[(i + #) % 16]".into(),
            7 => r.pick(&["@[i / 2 + #]", "@[i % 8 + #]"]).into(),
            _ => r.pick(&["t", "(1.5 - t)", "b[i]", "c[3]"]).into(),
        };
    }
    let (a, b) = (shape(r, depth - 1, vars), shape(r, depth - 1, vars));
    match r.below(12) {
        0..=3 => format!("({a} + {b})"),
        4..=6 => format!("({a} * {b})"),
        7..=8 => format!("({a} - {b})"),
        9 => format!("({a} / {b})"),
        10 => format!("(-{a})"),
        _ => format!("{a}.sqrt()"),
    }
}
fn shape_of_lane(r: &mut Rng, vars: usize) -> String { let k = r.below(4).to_string(); shape(r, 2, vars).replace('#', &k).replace('@', "Q") }
