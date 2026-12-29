// `clamp` of integers and of a trait of the program.
trait Q: Sized { fn clamp(self, lo: Self, hi: Self) -> i32; }
impl Q for i32 { fn clamp(self, lo: Self, hi: Self) -> i32 { 99 } }
fn main() { println!("{}", 5i32.clamp(1, 9)); }
