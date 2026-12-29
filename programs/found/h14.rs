// a: crash, the address of a local that is only an operand of a comparison.
// rustc 1.100.1: prints `false`
// Pon: exit -11: 
// Place: check/operator.rs `overloaded_comparison`: the branch with `refer(..)` gives the operand no address (as t03; also with `<`).
struct E(i32);
impl PartialEq<&i32> for E { fn eq(&self, o: &&i32) -> bool { self.0 == **o } }
fn main() { let x = 7; println!("{}", E(7) != &x); }
