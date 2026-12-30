// What stands before a value is written although its `fmt` panics.
use std::fmt;
struct B(i32);
impl fmt::Display for B { fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result { f.write_str("in ")?; if self.0 > 0 { return Err(fmt::Error) } panic!("no {}", self.0) } }
fn main() { let n = std::env::args().count() as i32; if n > 5 { panic!("a{} b", B(1)) } println!("before {} after", B(n - 1)); }
