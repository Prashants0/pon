// HIGH wrong accept. Stable rustc 1.100.1 edition 2024 debug and -O reject
// associated const equality (E0658) even for a discarded type. Tovi debug and
// --release print 7. Same with $a:path.
// crates/tovi_front/src/parse/grammar.rs:144 accepts is_number() after '='.
// Reject associated const equality as unsupported while retaining Item = Type.
macro_rules! m { ($a:ty) => { 7 } }
fn main(){println!("{}",m!(Foo<T=3>));}
