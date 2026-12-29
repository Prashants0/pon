// ACCEPTED, rustc refuses (E0774, `derive` may only be applied to structs, enums and unions): an attribute before a macro call or a macro
// definition goes to the next item. Pon prints "P". Also #[derive(Debug)] f!(P); with the struct in f!, and #[inline] macro_rules! ..
// (E0518). In pon33 and pon36.
macro_rules! f { () => {} }
#[derive(Debug)] f!();
struct P;
fn main() { println!("{:?}", P); }
