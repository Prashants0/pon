// LOW valid discarded function pointer type refused. rustc 2024 debug and -O
// print 7. Tovi debug and --release report unsupported. Same for unsafe fn(i32).
// crates/tovi_front/src/parse/grammar.rs type_here accepts only for or fn at
// the start of a function pointer. Parse optional unsafe and extern with ABI
// before fn when validating the capture.
macro_rules! m { ($a:ty) => { 7 } }
fn main(){println!("{}",m!(extern "C" fn()));}
