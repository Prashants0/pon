// LOW valid Rust refused. rustc 2024 debug and -O print 7. Tovi debug and
// --release report unsupported vis. The visibility is parsed but discarded.
// crates/tovi_front/src/macros/rules.rs:344 rejects every pub(in path).
// Parse its simple path syntax and defer resolution until the visibility is emitted.
macro_rules! m { ($a:vis S) => { 7 } }
fn main(){println!("{}",m!(pub(in bad) S));}
