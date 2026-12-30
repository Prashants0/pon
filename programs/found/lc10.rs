// False type-mismatch, no rustc code. Parser assumes user-defined enumerate always yields pairs.
struct A;
impl A { fn enumerate(&self) -> Vec<i32> { vec![3,4] } }
fn main() { for n in A.enumerate() { println!("{n}"); } }
