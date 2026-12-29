// A 128-bit integer printed in the middle of an expression must not disturb what was calculated before it.
#[inline(never)]
fn id(x: u32) -> u32 { x }
fn sum(w: u128) -> u32 {
    let mut r = 0;
    let mut j = 0;
    while j < 3 { r += id(1000 + j) + { print!("{} ", w); id(4) * id(5) + id(6) }; j += 1; }
    r
}
fn show(w: u128) {
    let mut j = 0;
    while j < 3 { print!("{} {} ", id(1000 + j), { print!("{} ", w); id(4) + id(5) }); j += 1; }
    println!();
}
fn straight(w: u128) -> u32 { let k = id(3); let z = id(1000) + { print!("{} ", w); id(4) + id(k) }; z + k }
fn main() {
    println!("{}", sum(77));
    show(77);
    println!("{}", straight(77));
}
