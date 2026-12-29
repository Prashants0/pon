// Daemon: after the edit `main` still takes what `g` hides for a vec::IntoIter; right is 3.
trait Tr { fn items(&self) -> Vec<i32>; }
struct Zz;
impl Zz { fn items(&self) -> [i32; 3] { [1, 2, 3] } }
impl Tr for Zz { fn items(&self) -> Vec<i32> { vec![1, 2] } }
fn zz() -> Zz { Zz }
fn g() -> impl Iterator<Item = i32> { zz().items().into_iter() }
fn main() { println!("{}", g().count()); }
