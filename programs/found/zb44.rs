// 5d7d86ac1. rustc 1.100.1 accepts. Tovi refuses the shift on &Wrapping<i8>.
// std.tovi:1443-1444 and 1505-1506 have only owned Wrapping and owned usize.
// Add reference forwarding for Shl, Shr and their assignment variants.
use std::num::Wrapping;
fn main() {
    let mut a = Wrapping(-128i8);
    let x = &a << &2usize;
    a <<= &2usize;
    println!("{x:?} {a:?}");
}
