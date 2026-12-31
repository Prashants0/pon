//! The same operation on several numbers at once. TOVI_CASES, TOVI_SEED.
mod common;
use common::{End, compare, random::Rng, run_ir, run_ssa};
use tovi_ir::*;
use tovi_opt::{Options, Use, optimize_in_program_for, pass};
use tovi_ssa::{Func, Op};
use std::collections::HashMap;

fn front(src: &str) -> (Vec<IrFn>, SymId) {
    let items = tovi_front::scan(src).unwrap_or_else(|d| panic!("{d:?}\n{src}"));
    let mut sigs = tovi_front::Sigs::new();
    for i in &items { let s = sigs.intern(&i.name); sigs.set(s, Some(i.sig.clone())) }
    let mut funcs = items.iter().filter(|i| i.is_fn()).map(|i| match tovi_front::lower_fn(&src[i.start as usize..i.end as usize], i, &sigs) { Ok(l) => l.ir, Err(d) => panic!("{d:?}\n{src}") }).collect();
    tovi_front::complete(&mut funcs, &sigs);
    (funcs, sigs.intern("work"))
}
/// Steps for one run of a program
const FUEL: u64 = 1_000_000;
/// The function `work` on ARM64 and on x86-64, after the first one gave the right answers with it.
fn best(src: &str, inputs: &[Vec<u64>]) -> [Func; 2] {
    let (fns, work) = front(src);
    // Without inlining, so that it stays apart.
    let o = Options { overflow_checks: false, passes: !pass::INLINE };
    for o in [o, Options { passes: u32::MAX, ..o }, Options { passes: pass::PAIRS, ..o }] { compare(&fns, fns[0].sym, inputs, o, FUEL).unwrap_or_else(|e| panic!("{e}\n{src}")); }
    [Platform::LinuxArm64, Platform::LinuxX64].map(|p| {
        let map: HashMap<SymId, Func> = fns.iter().map(|f| (f.sym, optimize_in_program_for(f, &|s| fns.iter().find(|f| f.sym == s), &|_| Use::default(), o, p).func)).collect();
        for f in map.values() { tovi_ssa::verify::verify(f).unwrap_or_else(|e| panic!("{e}\n{src}\n{}", tovi_opt::print(f))); }
        for a in inputs {
            let (want, got) = (run_ir(&fns, fns[0].sym, a, false, FUEL), run_ssa(&map, fns[0].sym, a, FUEL * 8, &HashMap::new()));
            assert_ne!(want.1, End::GaveUp, "too few steps to compare anything\n{src}");
            assert_eq!((&want.0, &want.1), (&got.0, &got.1), "{a:?}\n{src}\n{}", map.values().map(tovi_opt::print).collect::<String>());
        }
        map[&work].clone()
    })
}
fn nodes(f: &Func) -> impl Iterator<Item = &tovi_ssa::Node> { f.blocks.iter().flat_map(|b| &b.nodes).map(|v| f.node(*v)) }
/// (operations on two or four numbers, on single ones, values put together, taken out)
fn count(f: &Func) -> (usize, usize, usize, usize) {
    println!("{}", tovi_opt::print(f));
    let does = |o: &Op| matches!(o, Op::Bin { .. } | Op::Neg { .. } | Op::Float { .. });
    (
        nodes(f).filter(|n| does(&n.op) && n.ty.is_vector()).count(),
        nodes(f).filter(|n| does(&n.op) && n.ty.is_float() && !n.ty.is_vector()).count(),
        nodes(f).filter(|n| matches!(n.op, Op::Join { .. })).count(),
        nodes(f).filter(|n| matches!(n.op, Op::Half { .. })).count(),
    )
}
/// `body` works on three arrays; all of their numbers and what it returns are compared.
fn arrays(ty: &str, body: &str) -> [(usize, usize, usize, usize); 2] { arrays_of(ty, body).map(|f| count(&f)) }
fn arrays_of(ty: &str, body: &str) -> [Func; 2] {
    // The sign of what is no number is nobody's business.
    let table = |k: f64| (0..16).map(|i| format!("{:.2}{ty}", i as f64 * k + 0.25)).collect::<Vec<_>>().join(", ");
    let (p, q) = (table(0.5), table(-1.75));
    let body = constants(ty, body);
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
    best(&src, &[vec![0], vec![1], vec![0x1234_5678_9abc_def0], vec![u64::MAX], vec![987_654_321_123]])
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

/// A spring pulls on both of its ends. What is added to one and taken from the other is the same, so that each of the two alone
/// saves too little.
#[test]
fn enough_only_together() {
    let step = "let x = c[8] - c[0]; let y = c[9] - c[1]; let z = c[10] - c[2]; let f = 40.0 * ((x * x + y * y + z * z).sqrt() - 1.0);
        c[0] += x * f; c[8] -= x * f; c[1] += y * f; c[9] -= y * f; c[2] += z * f; c[10] -= z * f; f";
    for c in arrays("f64", step) { assert!(c.0 >= 4, "{c:?}") }
    arrays("f32", step);
    // The two ends may be the same place.
    arrays("f64", &step.replace("c[8]", "c[i % 8]").replace("c[9]", "c[i % 8 + 1]").replace("c[10]", "c[i % 8 + 2]"));
}

/// A point times a matrix of constants: products with 1 and equal products are not there, and still all lanes do the same.
#[test]
fn constant_matrices() {
    let point = |m: [[&str; 4]; 4]| (0..4).map(|i| format!("let w{i} = {}; ", (0..4).map(|j| format!("{} * p{j}", m[i][j])).collect::<Vec<_>>().join(" + "))).collect::<String>();
    let turn = |m| format!("let p0 = a[4]; let p1 = a[5]; let p2 = a[6]; let p3 = a[7]; {} a[4] = w0; a[5] = w1; a[6] = w2; a[7] = w3; 0.0", point(m));
    let around = [["0.75", "-0.5", "0.0", "0.125"], ["0.5", "0.75", "0.0", "-2.5"], ["0.0", "0.0", "1.0", "0.25"], ["0.0", "0.0", "0.0", "1.0"]];
    for c in arrays("f32", &turn(around)) { assert!(c.0 >= 5 && c.1 <= 2, "{c:?}") }
    arrays("f64", &turn(around));
    arrays("f32", &turn([["1.0", "0.0", "0.0", "0.0"], ["0.0", "1.0", "0.0", "0.0"], ["0.0", "0.0", "1.0", "0.0"], ["0.5", "0.5", "0.5", "1.0"]]));
    arrays("f32", &turn([["-0.0", "1.0", "1.0", "-1.0"], ["1.0", "1.0", "0.5", "0.5"], ["1.0", "0.5", "-0.5", "1.0"], ["2.0", "2.0", "2.0", "2.0"]]));
}

/// Beside numbers that are computed, one that is only moved or negated keeps its bits, also those of a signalling NaN.
#[test]
fn what_is_moved_keeps_its_bits() {
    let mut fours = 0;
    for (ty, int, nan) in [("f32", "u32", "0x7f80_0001"), ("f64", "u64", "0x7ff0_0000_0000_0001")] {
        for lane in 0..4 {
            for (made, moved) in [("a[#] * 1.5 * b[#]", "a[#]"), ("a[#] * t * a[#]", "a[#]"), ("a[#] * b[#]", "t"), ("a[#] + b[#] * t", "a[#]"), ("a[#] - t", "a[#]"), ("a[#] / t", "a[#]"), ("-(a[#] * b[#])", "-a[#]"), ("-(a[#] * b[#])", "a[#]"),
                ("(a[#] * 1.5 * b[#]).sqrt()", "a[#]"), ("a[#] * b[#] + b[#]", "a[#]")] {
                // What is computed from it as well must not give the changed one to the store.
                for more in ["", "d[0] = a[0] + c0; d[1] = a[1] + c1; d[2] = a[2] + c2; d[3] = a[3] + c3;", "d[0] = c0 * b[1]; d[1] = c1 * b[2]; d[2] = c2 * b[3]; d[3] = c3 * b[0];"] {
                    let lanes: String = (0..4).map(|i| format!("let c{i} = {}; ", if i == lane { moved } else { made }.replace('#', &i.to_string()))).collect();
                    let twice = lanes.replace("let c", "let e").replace(&format!("let e{lane} = {}", moved.replace('#', &lane.to_string())), &format!("let e{lane} = c{lane}"));
                    let src = format!("
fn main_(s: u64) -> u64 {{
    let odd = {ty}::from_bits({nan} + (s & 0) as {int});
    let mut a = [1.0{ty}, 2.0, 3.0, 4.0]; let b = [0.5{ty}, 1.5, 2.5, 3.5]; let mut c = [0.0{ty}; 4]; let mut d = [0.0{ty}; 4];
    a[{lane}] = odd;
    work(&a, &b, &mut c, &mut d, if s > 4 {{ odd }} else {{ 2.0 }});
    c[{lane}].to_bits() as u64
}}
fn work(a: &[{ty}; 4], b: &[{ty}; 4], c: &mut [{ty}; 4], d: &mut [{ty}; 4], t: {ty}) {{ {lanes} {more} {twice} c[0] = e0; c[1] = e1; c[2] = e2; c[3] = e3; }}");
                    for f in best(&src, &[vec![0], vec![5]]) { fours += nodes(&f).filter(|n| n.ty == Ty::F32x4 && matches!(n.op, Op::Bin { op: BinOp::Mul, .. })).count() }
                }
            }
        }
    }
    assert!(fours > 10, "{fours}");
}

/// Random rows of four that share halves with each other. A lane of each row is a signalling NaN, or came out of arithmetic with it.
#[test]
fn random_rows_with_a_nan() {
    let number = |name, or| std::env::var(name).map_or(or, |v| v.parse().unwrap());
    let (first, cases): (u64, u64) = (number("TOVI_SEED", 1), number("TOVI_CASES", if cfg!(debug_assertions) { 150 } else { 1500 }));
    for seed in first..first + cases {
        let r = &mut Rng(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1);
        let (bad, count) = (r.below(4), 4 + r.below(8));
        // The lanes of each row that hold it unchanged, and those from which nothing is known
        let (mut moved, mut lost) = (vec![1u8 << bad, 1 << bad], vec![0u8, 0]);
        let mut body = String::from("let v0 = [a[0], a[1], a[2], a[3]]; let v1 = [b[0], b[1], b[2], b[3]]; ");
        for n in 2..count + 2 {
            let (x, y, how) = (r.below(n), n - 1 - r.below(n.min(3)), r.below(10));
            let (mut m, mut l, mut row) = (0, 0, vec![]);
            for k in 0..4 {
                let (at, by) = (1u8 << k, ["t", "1.5", &format!("v{x}[{k}]")][r.below(3)].to_string());
                let odd = |v: usize| (moved[v] | lost[v]) & at != 0;
                let (text, of, made) = match how {
                    0..4 if k == bad => (format!("v{y}[{k}]"), y, false),
                    0..5 => (format!("v{y}[{k}] * {by}"), y, true),
                    5 | 6 => (format!("v{y}[{k}] + v{x}[{k}]"), y, true),
                    7 => (format!("-v{y}[{k}]"), y, false),
                    _ => { let of = if k < 2 { x } else { y }; (format!("v{of}[{k}]"), of, false) }
                };
                row.push(text);
                if made { if odd(of) || odd(x) { l |= at } } else { (m, l) = (m | moved[of] & at, l | lost[of] & at) }
            }
            body += &format!("let v{n} = [{}]; ", row.join(", "));
            moved.push(m);
            lost.push(l);
        }
        let (mut out, mut sum) = (String::new(), String::new());
        for q in 0..3 {
            let n = if q == 0 { count + 1 } else { r.below(count + 2) };
            for k in 0..4 {
                out += &format!("c[{}] = v{n}[{k}]; ", q * 4 + k);
                if lost[n] >> k & 1 == 0 { sum += &format!("h = h * 31 + c[{}].to_bits() as u64; ", q * 4 + k) }
            }
        }
        let src = format!("
fn main_(s: u64) -> u64 {{
    let mut a = [1.0f32, 2.0, 3.0, 4.0]; let mut b = [0.5f32, 1.5, 2.5, 3.5]; let mut c = [0.0f32; 12]; let mut h = 7u64;
    a[{bad}] = f32::from_bits(0x7f80_0001 + s as u32); b[{bad}] = f32::from_bits(0xff80_0100 + s as u32);
    work(&a, &b, &mut c, 2.0 + s as f32);
    {sum} h
}}
fn work(a: &[f32; 4], b: &[f32; 4], c: &mut [f32; 12], t: f32) {{ {body} {out} }}");
        best(&src, &[vec![0], vec![5]]);
    }
}

/// Random straight pieces of code with groups of similar statements, not all of which can be done at once.
#[test]
fn random_pieces() {
    let number = |name: &str, or: u64| std::env::var(name).ok().and_then(|s| s.parse().ok()).unwrap_or(or);
    let (first, cases) = (number("TOVI_SEED", 1), number("TOVI_CASES", if cfg!(debug_assertions) { 150 } else { 600 }));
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
            let kind = r.below(5);
            // Kind 4: what is computed goes to two places.
            let (to, op) = (r.pick(&["c[i % 8 + #]", "c[(i + #) % 16]", "a[# + 9]", "a[# + 2]", "c[# + 1]"]), r.pick(&["-=", "+=", "=", "*="]));
            for k in 0..n {
                let mut e = shape.replace("#", &k.to_string());
                while e.contains('@') { e = e.replacen('@', if r.one_in(4) { "Q" } else { "P" }, 1) }
                if r.one_in(12) { e = shape_of_lane(&mut r, vars) }
                body += &match kind {
                    0 | 1 => { let to = if r.one_in(9) { "c" } else { "a" }; format!("{to}[{}] = {e}; ", base + k) },
                    2 => format!("c[(i + {k}) % 16] = {e}; "),
                    4 => { vars += 1; format!("let v{0} = {e}; a[{1}] += v{0}; {2} {op} v{0}; ", vars - 1, base + k, to.replace('#', &k.to_string())) }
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
        return match r.below(11) {
            // Constants, some of which make the operation with them go away, and the same number in two lanes
            9 => format!("K{}#", r.below(3)),
            10 => r.pick(&["b[# / 2]", "a[# % 2 + 4]"]).into(),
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
/// `K12`: number 2 of row 1
fn constants(ty: &str, body: &str) -> String {
    let mut e = body.to_string();
    for (i, row) in [["1.0", "0.0", "0.0", "1.0"], ["0.75", "-0.5", "1.0", "0.0"], ["-0.0", "1.0", "0.75", "0.75"]].iter().enumerate() {
        for (k, c) in row.iter().enumerate() { e = e.replace(&format!("K{i}{k}"), &format!("({c}{ty})")) }
    }
    e
}

/// Does the parameter of a block hold a vector?
fn stays(f: &Func) -> bool { f.blocks.iter().flat_map(|b| &b.params).any(|&p| f.ty(p).is_vector()) }
/// `turn` is what a loop over `j` does to the sums `x`, `y`, `z` and `n`.
fn summed(ty: &str, turn: &str) -> [bool; 2] {
    arrays_of(ty, &format!("
        let mut x = 0.0{ty}; let mut y = 0.0{ty}; let mut z = t; let mut n = 0.0{ty};
        let mut j = 0usize;
        while j < 13 {{ {turn} j += 1; }}
        c[i] = x; c[(i + 1) % 16] = y; c[(i + 2) % 16] = z; n")).map(|f| { println!("{}", tovi_opt::print(&f)); stays(&f) })
}
#[test]
fn sums_side_by_side() {
    for ty in ["f64", "f32"] {
        assert_eq!(summed(ty, "x += a[j]; y += a[j + 1];"), [true; 2]);
        // Behind a branch, with more than one way on
        assert_eq!(summed(ty, "if b[j] > t { x += a[j]; y += a[j + 1]; z += a[j + 2]; }"), [true; 2]);
        assert_eq!(summed(ty, "if b[j] < t { j += 2; continue; } x += a[j]; y += a[j + 1];"), [true; 2]);
        assert_eq!(summed(ty, "if b[j] < t { x = b[j + 1] - x; y = b[j + 2] - y; } x -= a[j]; y -= a[j + 1]; if b[j] > 9.0 { break; } x *= t; y *= t;"), [true; 2]);
        // What is added was loaded before the loop wrote there: loading it again would give something else.
        for write in ["a[j] = t;", "a[j + 1] = t;", "a[i] = 7.0;", "if b[j] > t { a[j + 1] = b[j]; }"] {
            summed(ty, &format!("let p = a[j]; let q = a[j + 1]; {write} x += p; y += q;"));
            summed(ty, &format!("let p = a[j]; let q = a[j + 1]; let r = a[j + 2]; {write} if b[j] > 1.0 {{ x -= p; y -= q; z -= r; }}"));
        }
        // One of them is looked at, they are not alike, or each comes from the other one.
        assert_eq!(summed(ty, "x += a[j]; y += a[j + 1]; if y > 9.0 { n += 1.0; }"), [false; 2]);
        assert_eq!(summed(ty, "x += a[j]; y -= a[j + 1];"), [false; 2]);
        assert_eq!(summed(ty, "let o = x; x = y + a[j]; y = o + a[j + 1];"), [false; 2]);
        // Each with itself
        for step in ["x -= x * b[j]; y -= y * b[j + 1];", "x = (x + a[j]) * (x - t); y = (y + a[j + 1]) * (y - t);", "x *= x; y *= y;"] { assert_eq!(summed(ty, step), [false; 2]) }
        // The second loop takes what the first one made.
        assert_eq!(summed(ty, "x += a[j]; y += a[j + 1]; j += 1; } j = 0; while j < 9 { z -= x; n -= y; z *= b[j]; n *= b[j + 1];"), [true; 2]);
        // Two ways out, right into the next loop, which calls something: the lanes are taken out before it.
        for f in arrays_of(ty, &format!("let mut x = 0.0{ty}; let mut y = 0.0{ty}; let mut z = 1.0{ty}; let mut n = 0.0{ty}; let mut j = 0usize;
            loop {{ x += a[j]; y += a[j + 1]; j += 1; if j > 9 {{ n = 1.0; break; }} z = z * 0.5 + a[j]; if z > t {{ n = z; break; }} }}
            j = 0; loop {{ n = n * 0.5 + bits(b[j]) as {ty} * x - y; j += 1; if j >= i {{ break; }} }} n")) {
            assert!(stays(&f));
            for b in &f.blocks { assert!(b.loop_depth == 0 || !b.nodes.iter().any(|v| matches!(f.node(*v).op, Op::Half { .. })), "{}", tovi_opt::print(&f)) }
        }
        // Not where the loop itself calls something
        assert_eq!(summed(ty, &format!("x += a[j]; y += a[j + 1]; n += bits(b[j]) as {ty};")), [false; 2]);
    }
}

/// A sum of the two sums, needed only behind the loop, belongs to both of them: they stay apart.
#[test]
fn sums_that_meet() {
    let start = "let mut x = 0.0f64; let mut y = 0.0f64; let mut j = 0usize; loop { x += a[j]; y += a[j + 1]; j += 1;";
    for turn in [
        "let s = x + y; x *= 0.5; y *= 0.5; if j >= 13 { return s; } }",
        "let s = x + y; if j >= 13 { return s; } x *= 0.5; y *= 0.5; if b[j] > t { return s * 2.0; } }",
        "let mut s = t; if b[j] < 3.0 { s = x + y; x -= t; y -= t; } if j >= 13 { return s; } }",
    ] { assert_eq!(arrays_of("f64", &format!("{start} {turn}")).map(|f| stays(&f)), [false; 2]) }
}
/// The same operations, but not one after the other: in one sum two of them start from the same number.
#[test]
fn sums_that_branch() {
    for ty in ["f64", "f32"] {
        for turn in [
            "(x, y, z, w) = (q + z + 0.0, q + w + 1.0, q + w, p + y + 3.0); (x, y, z, w) = (q + x, q + w + 1.0, p + x, q + z);",
            "let e = x + p; let f = y + p; let g = e + q; let h = f + q; z = g + 1.5; w = f + 1.5; x = g + 2.5; y = h + 2.5;",
        ] {
            arrays_of(ty, &format!("let p = a[1]; let q = b[2]; let mut x = p; let mut y = q; let mut z = a[3]; let mut w = b[4];
                let mut j = 0usize; while j < i {{ {turn} j += 1; }} x * 1.5 + y * 2.0 + z * 3.0 + w * 4.0"));
        }
    }
}
/// Out of an inner loop right behind the outer one, where the way back to the outer one gets a block of its own
#[test]
fn sums_of_two_loops() {
    arrays_of("f32", "let mut s = 0.0f32; let mut q = 0.0f32; let mut x = 0.0f32; let mut y = 0.0f32; let mut z = 0.0f32; let mut k = 0usize; let mut n = 0usize;
        while n == 0 {
            s += b[k + 1]; y = (y + b[i % 8 + 3]) * t;
            let mut j = 0usize;
            while j < 5 { q += b[i % 8 + 4] + b[j]; y += a[k * 4 % 13 + 2]; z += a[k * 4 % 13 + 3]; if k == 4 { n = 1; break; } j += 1; }
            k += 1;
        }
        let mut j = 0usize; while j < 13 { x += c[j + 1]; y += c[j + 2]; j += 1; }
        c[0] = s; c[1] = q; c[2] = x; c[3] = y; z");
}

/// Four sums that begin with two numbers of the loop before and two products behind it: one operation with a factor of 1.
#[test]
fn sums_that_begin_elsewhere() {
    let step = "let x = i % 6; let mut s0 = b[1]; let mut s1 = b[2]; let mut j = 0; while j < i { s0 = s0 * a[j]; s1 = a[j] - s1; j += 1; }
        let mut s2 = t * ((a[x] * b[x] - c[x]) * a[x + 2] + c[x + 4]); let mut s3 = t * ((a[x + 1] * b[x + 1] - c[x + 1]) * a[x + 3] + c[x + 5]);
        j = 0; while j < 13 { s0 += a[j]; s1 += a[j + 1]; s2 += a[j + 2]; s3 += a[j + 3]; j += 1; }
        c[0] = s0; c[1] = s1; c[2] = s2; c[3] = s3; t";
    for f in arrays_of("f32", step) { assert!(stays(&f)) }
}

/// Random loops with sums, some of which can go together.
#[test]
fn random_sums() {
    let number = |name: &str, or: u64| std::env::var(name).ok().and_then(|s| s.parse().ok()).unwrap_or(or);
    let (first, cases) = (number("TOVI_SEED", 1), number("TOVI_CASES", if cfg!(debug_assertions) { 120 } else { 500 }));
    let mut vectors = 0;
    for seed in first..first + cases {
        let mut r = Rng(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1);
        let ty = if r.one_in(3) { "f64" } else { "f32" };
        let groups: Vec<usize> = (0..1 + r.below(3)).map(|_| r.pick(&[2, 3, 4, 4])).collect();
        let each = |f: &dyn Fn(usize, usize) -> String| groups.iter().enumerate().flat_map(|(g, &n)| (0..n).map(move |k| (g, k))).map(|(g, k)| f(g, k)).collect::<String>();
        let mut body = String::new();
        let start = r.pick(&["0.0", "t", "b[3]"]).to_string();
        body += &each(&|g, k| format!("let mut s{g}{k}: {ty} = {}; let mut l{g}{k} = t; ", if k == 1 { &start } else { "0.0" }));
        let outer = r.one_in(2);
        if outer { body += "let mut k = 0usize; while k < 3 { " }
        for _ in 0..1 + r.below(2) {
            body += "let mut j = 0usize; while j < 11 { j += 1; ";
            turn(&mut r, &groups, 2, &mut body);
            body = body.replace(" as T;", &format!(" as {ty};"));
            body += "} ";
            if r.one_in(2) { body += &each(&|g, k| format!("c[(i + {}) % 16] = s{g}{k}; ", g * 4 + k)) }
            if r.one_in(3) { body += &format!("b[5] = bits(b[6]) as {ty}; ") }
            if r.one_in(3) { body += "let t = t + (s00 + s01) * 0.5; " }
            // Some of them get something new, perhaps in a block of their own. The others are the same, or that times 1.
            if r.one_in(3) {
                let deep = r.one_in(2);
                let test = r.pick(&["if a[2] > t { return t; } ", "if b[4] < t { ", ""]);
                body += test;
                body += &each(&|g, k| if (k < 2) == (g == 1) { format!("s{g}{k} = t * {}; ", if deep { format!("((a[{}] * b[{}] - c[{}]) * a[{k}] + b[{k}])", k + 6, k + 8, k + 4) } else { ["a[1]", "b[2]", "a[7]", "l00"][k].into() }) } else { String::new() });
                if r.one_in(2) { body += "c[8] = t * a[3]; c[13] = b[9] * t; b[12] = t * b[1]; " }
                if test.ends_with("{ ") { body += "} " }
            }
        }
        if outer { body += "k += 1; } " }
        body += &each(&|g, k| format!("c[{}] += s{g}{k}; a[{}] -= l{g}{k}; ", g * 4 + k, g * 4 + k));
        body += "t";
        for f in arrays_of(ty, &body) { vectors += stays(&f) as u64 }
    }
    println!("{vectors} functions with vectors for a whole loop");
    assert!(cases < 100 || vectors > cases / 4);
}
/// What one turn does.
fn turn(r: &mut Rng, groups: &[usize], depth: usize, out: &mut String) {
    for _ in 0..1 + r.below(3) {
        let c = r.below(12);
        let test = r.pick(&["b[j] > t", "j % 3 == 1", "a[j] < b[j]", "j > i"]);
        match c {
            0 => *out += &format!("if {test} {{ {} }} ", r.pick(&["continue;", "break;", "b[7] = bits(b[1]) as T; break;", "a[9] = bits(b[j]) as T; break;"])),
            1..=3 if depth > 0 => {
                *out += &format!("if {test} {{ ");
                turn(r, groups, depth - 1, out);
                if r.one_in(2) { *out += "} else { "; turn(r, groups, depth - 1, out) }
                *out += "} ";
            }
            // Loaded, perhaps written, and only then used
            5 => {
                let (g, at) = (r.below(groups.len()), r.pick(&["j", "j", "i % 8", "2"]));
                *out += "{ ";
                for k in 0..groups[g] { *out += &format!("let p{k} = a[{at} + {k}]; ") }
                *out += &format!("if {test} {{ a[{at} + {}] = {}; }} ", r.below(4), r.pick(&["t", "b[j]", "1.5"]));
                if r.one_in(2) { *out += &format!("a[{at} + {}] = b[i]; ", r.below(4)) }
                let op = r.pick(&["+", "-", "*"]);
                for k in 0..groups[g] { *out += &format!("s{g}{k} = s{g}{k} {op} p{k}; ") }
                *out += "} ";
            }
            // One number after the other, and two that come from any of them. One is only needed behind the loop.
            6 => {
                let g = r.below(groups.len());
                let from = [r.pick(&["s", "e", "h"]), r.pick(&["e", "h"])];
                *out += "{ ";
                for k in 0..groups[g] {
                    let mut of = from.map(|f| if f == "s" { format!("s{g}{k}") } else { format!("{f}{k}") });
                    if r.one_in(3) { of[r.below(2)] = format!("{}{k}", r.pick(&["e", "h"])) }
                    if r.one_in(9) { of.swap(0, 1) }
                    *out += &format!("let e{k} = s{g}{k} + a[j + {k}]; let h{k} = e{k} * t; l{g}{k} = {} + 1.5; s{g}{k} = {} + 2.5; ", of[0], of[1]);
                }
                *out += "} ";
            }
            4 if r.one_in(3) => *out += r.pick(&["a[j] = t; ", "a[(i + j) % 16] += 1.0; ", "b[2] = a[j]; ", "if s00 > 99.0 { break; } "]),
            _ => {
                let g = r.below(groups.len());
                let e = shape(r, 2, 0).replace("c[", "b[").replace('@', "P");
                let e = if r.one_in(2) { format!("a[j + # % 5]") } else { e };
                let st = r.pick(&["s = s + E; ", "s = s + E; ", "s = s - E; ", "s = E - s; ", "s = s * E; ", "s = s + E; s = s * t; ", "s = E; ", "s = s - s * E; ", "s = (s + t) * (s - E); ", "s = s - O; ", "s = O - s; s = s * E; "]);
                // Another sum, which may be from the loop before
                let o = r.pick(&(0..groups.len()).filter(|&o| groups[o] >= groups[g]).collect::<Vec<_>>());
                for k in 0..groups[g] { if !r.one_in(25) { *out += &st.replace('s', &format!("s{g}{k}")).replace('O', &format!("s{o}{k}")).replace('E', &e.replace('#', &k.to_string())) } }
            }
        }
    }
}
