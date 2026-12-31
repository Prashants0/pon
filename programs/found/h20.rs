// a: derived PartialOrd next to derived Ord: rustc 1.100 calls cmp of the fields, Tovi their partial_cmp.
// rustc 1.100.1: prints `false`
// Tovi: prints `true`
// Place: lower/known.rs `order_value(.., total: false)`.
use std::cmp::Ordering;
#[derive(PartialEq, Eq, PartialOrd)] struct X(i32);
impl Ord for X { fn cmp(&self, o: &X) -> Ordering { o.0.cmp(&self.0) } }
#[derive(PartialEq, Eq, PartialOrd, Ord)] struct Y(X);
fn main() { println!("{}", Y(X(1)) < Y(X(2))); }
