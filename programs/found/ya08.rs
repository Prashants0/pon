// A bool, a 64-bit number and a length at one offset, in values that come together from three ways before they are stored.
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
