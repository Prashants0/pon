// d: refused with "endless-types", which has nothing to do with it.
// rustc 1.100.1: prints `[1, 3]`
// Tovi: exit 1: error[endless-types]: `a function of the library` needs itself again for ever larger types; let it call itself with the types that it has, or use an enum or a `Vec` for what grows
// Place: as h04: calls of `next` in the library find the trait of the program.
trait A { fn next(&mut self) -> Option<i32> { None } }
impl<T> A for T {}
fn main() { println!("{:?}", [3, 1].iter().rev().collect::<Vec<_>>()); }
