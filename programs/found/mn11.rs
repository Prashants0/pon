// LOW valid discarded item refused. rustc 2024 debug and -O print 7.
// Tovi debug and --release report unsupported. Same for unsafe fn.
// crates/tovi_front/src/macros/rules.rs:418 and parse/grammar.rs item_here:
// recognize legal function qualifiers before fn in syntax-only matching,
// leaving the support check for when the item is emitted.
macro_rules! m { ($a:item) => { 7 } }
fn main(){println!("{}",m!(async fn f(){}));}
