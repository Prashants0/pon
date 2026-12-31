// LOW (wrong accept, new lint incomplete): a field of a struct literal and an element of an array literal have no known value (a tuple literal has); rustc refuses both functions. crates/tovi_front/src/certain.rs, Known::find (K::Field, K::Index)
struct P { a: u8 }
fn f() -> u8 { P { a: 255 }.a + 1 }
fn g() -> u8 { [255u8, 1][0] + 1 }
fn main() { println!("m"); }
