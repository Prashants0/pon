// HIGH wrong accept. rustc 2024 debug and -O reject a missing initializer.
// Tovi debug and --release print 7.
// crates/tovi_front/src/macros/rules.rs:385 accepts a prefixed brace group without
// parsing its contents. Parse the const or unsafe block before accepting an expr
// or stmt capture, or return unsupported.
macro_rules! m { ($a:expr) => { 7 } }
fn main(){println!("{}",m!(const {let x = ;}));}
