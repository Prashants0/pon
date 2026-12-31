// HIGH wrong accept. rustc 2024 debug and -O reject the second '<' (expected
// identifier). Tovi debug and --release print 7. Also in discarded function bodies.
// crates/tovi_front/src/parse.rs:1770 continues after generic arguments without
// requiring the following :: to introduce a segment. Require a segment name
// before accepting another argument list. Preserve a::<T>::f::<U>().
macro_rules! m { ($a:expr) => { 7 } }
fn main(){println!("{}",m!(a::<T>::<U>()));}
