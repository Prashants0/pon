// HIGH wrong accept. rustc 2024 debug and -O require a separator between types.
// Tovi debug and --release print 7. Also occurs with $a:ty.
// crates/tovi_front/src/macros/rules.rs:386-394,404-426 counts angle brackets and
// even falls back to that after a type parse error. Parse the generic argument list
// and propagate syntax errors. Refuse unrecognized forms.
macro_rules! m { ($a:path) => { 7 } }
fn main(){println!("{}",m!(Vec<i32 i32>));}
