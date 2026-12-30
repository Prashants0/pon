// pon-layout 98626ee4d. A silent wrong bool, --release only (seen on macOS ARM64; the cause is in the optimizer, so for all targets).
// Expected (rustc, both modes, and Pon debug): "2 false true", "2 true false". Got (Pon --release): "2 false false", "2 true true".
// Cause: crates/pon_opt/src/promote.rs, `Words::add`. The bool, the second u64 of `I::B` and the third usize of `O::Y` are at
// offset 24. The cell of `new` first gets the bool, then the u64 (now U64, and that a bool was in it is forgotten), then the
// usize: only U64 is added to `Func::mixes`. The front end does not have the bool either: `scalars_of` in layout.rs:602 lists it as
// U8, as something overlaps it, so `Shape::odd` has U8. `*p = new` becomes a store of a Usize, and the load of the bool behind it
// passes over that store (mem.rs:324, `Write::hits`) and finds `s.b = k`.
// With Bool in the mask the result is right. 9dd37d709 has no `mixes`.
#[derive(Clone, Copy)] struct S { x: u64, b: bool }
#[derive(Clone, Copy)] enum I { A(S), B(u64, u64) }
#[derive(Clone, Copy)] enum O { X(I), Y(usize, usize, usize) }
#[inline(never)]
fn change(p: &mut O, way: u8, k: bool, n: usize) -> bool {
    let O::X(I::A(s)) = p else { return false };
    s.b = k;
    let new = match way { 0 => O::Y(n, n, n), 1 => O::X(I::B(n as u64, 5)), _ => O::X(I::A(S { x: 1, b: !k })) };
    *p = new;
    match p { O::X(I::A(s)) => s.b, _ => false }
}
fn main() {
    // Through a list, so that it is not made a part of `main`.
    let list: [fn(&mut O, u8, bool, usize) -> bool; 2] = [change, |_, _, k, _| k];
    for way in 0..3 {
        for k in [false, true] {
            let mut o = O::X(I::A(S { x: 7, b: true }));
            let b = list[way as usize / 3](&mut o, way, k, 256);
            println!("{way} {k} {b}");
            if let O::X(I::A(s)) = o { println!("{} {}", s.x, s.b) }
            if let O::X(I::B(a, b)) = o { println!("{a} {b}") }
            if let O::Y(a, b, c) = o { println!("{a} {b} {c}") }
        }
    }
}
