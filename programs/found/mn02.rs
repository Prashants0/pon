// HIGH wrong accept. rustc 2024 debug and -O reject the missing parameter name.
// Tovi debug and --release print 7. Also occurs with $a:stmt.
// crates/tovi_front/src/macros/rules.rs:430-465 scans to braces or a semicolon.
// Parse the complete item's syntax, including parameters and body, before accepting
// a capture even when discarded. Refuse unsupported syntax.
macro_rules! m { ($a:item) => { 7 } }
fn main(){println!("{}",m!(fn broken(,) {}));}
