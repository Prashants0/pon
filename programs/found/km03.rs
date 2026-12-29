// LOW (wrong accept, new lint incomplete): an unused constant of an `impl` whose condition goes through a call; rustc: this operation will panic at runtime. With a constant outside of an `impl`, rustc accepts it.
const T: u32 = 0;
struct X;
impl X { const Y: i32 = if T.wrapping_mul(2) == 0 { 3 } else { 1 / 0 }; }
fn main() { println!("m"); }
