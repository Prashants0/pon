//! Code for both processors of functions with operations on several numbers at once. The allocation is checked for both.
use pon_ir::*;
use pon_opt::{Options, Use, optimize_in_program_for, pass};

fn front(src: &str) -> Vec<IrFn> {
    let items = pon_front::scan(src).unwrap_or_else(|d| panic!("{d:?}\n{src}"));
    let mut sigs = pon_front::Sigs::new();
    for i in &items { let s = sigs.intern(&i.name); sigs.set(s, Some(i.sig.clone())) }
    let mut funcs = items.iter().filter(|i| i.is_fn()).map(|i| match pon_front::lower_fn(&src[i.start as usize..i.end as usize], i, &sigs) { Ok(l) => l.ir, Err(d) => panic!("{d:?}\n{src}") }).collect();
    pon_front::complete(&mut funcs, &sigs);
    funcs
}

/// More vectors at once than there are registers, and some in every place where one can be on the stack.
#[test]
fn more_than_fit() {
    for ty in ["f64", "f32"] {
        for n in [4usize, 12, 40, 70] {
            let mut body = String::new();
            for i in 0..n { body += &format!("let v{i} = a[{i}] * b[{}] + t; ", (i + n / 4 * 2) % n) }
            for i in 0..n { body += &format!("a[{i}] = -(v{i} / v{}) - v{}.sqrt(); ", (i + n / 4 * 2) % n, (i + 2) % n) }
            for k in [1, 3] { body += &format!("a[0] += v{k}; ") }
            // What is only read is loaded number by number.
            body += "b[0] = t;";
            let src = format!("fn f(a: &mut [{ty}; {n}], b: &mut [{ty}; {n}], t: {ty}) {{ {body} }}");
            let f = &front(&src)[0];
            for platform in [Platform::MacArm64, Platform::LinuxArm64, Platform::LinuxX64, Platform::MacX64, Platform::WinX64] {
                let f = optimize_in_program_for(f, &|_| None, &|_| Use::default(), Options { overflow_checks: false, passes: !pass::SOON }, platform).func;
                let vectors = f.nodes.iter().filter(|n| n.ty.is_vector()).count();
                assert!(vectors >= n, "{vectors} vectors\n{}", pon_opt::print(&f));
                for force in 0..3 { if let Err(e) = pon_emit::emit_limited_for(&f, platform, force) { panic!("{platform:?} {force}: {}\n{}", e.chars().take(3000).collect::<String>(), pon_opt::print(&f)) } }
            }
        }
    }
}

/// Behind a loop, a vector may still be in use when something is called. Of the registers that a call keeps on ARM64, it keeps 8 bytes.
#[test]
fn in_use_across_a_call() {
    let turn = "x += a[i]; y += a[i + 1]; i += 1;";
    for (ty, behind) in [("f64", "x + y"), ("f32", "x + y"), ("f32", "(x + y) * (z + w)"), ("f64", "x * 2.0 - y")] {
        let turn = format!("{turn} {}", if behind.contains('w') { "z += a[i + 1]; w += a[i + 2];" } else { "" });
        for rest in [
            format!("loop {{ {turn} if i >= n {{ break; }} }} t = g(t); {behind} + t"),
            // Only on one of the ways out
            format!("loop {{ {turn} if i >= n {{ break; }} if a[i] > t {{ t = g(t); break; }} }} {behind} + t"),
            // Two ways out, right into the next loop
            format!("loop {{ {turn} if i >= n {{ t = 1.0; break; }} r = r * 0.5 + a[i]; if r > t {{ t = r; break; }} }} let mut j = 0; loop {{ t = g(t) * x - y; j += 1; if j >= n {{ break; }} }} {behind} + t"),
        ] {
            let src = format!("fn g(x: {ty}) -> {ty} {{ x }}\nfn f(a: &mut [{ty}; 40], n: usize, s: {ty}) -> {ty} {{
                let mut x = 0.0; let mut y = 0.0; let mut z = 0.0; let mut w = 0.0; let mut r = 1.0; let mut t = s; let mut i = 0; {rest} }}");
            let f = &front(&src)[1];
            for platform in [Platform::MacArm64, Platform::LinuxArm64, Platform::LinuxX64, Platform::MacX64, Platform::WinX64] {
                let f = optimize_in_program_for(f, &|_| None, &|_| Use::default(), Options { overflow_checks: false, passes: !pass::SOON }, platform).func;
                assert!(f.nodes.iter().any(|n| n.ty.is_vector()), "{}", pon_opt::print(&f));
                for force in 0..3 { if let Err(e) = pon_emit::emit_limited_for(&f, platform, force) { panic!("{platform:?} {force}: {}\n{}", e.chars().take(3000).collect::<String>(), pon_opt::print(&f)) } }
            }
        }
    }
}
