// LOW needless refusal. rustc 2024 debug and -O print 7 without loading a file.
// Tovi debug and --release report unsupported, expected '{', found ';'.
// crates/tovi_front/src/parse/grammar.rs item_here always calls items for mod.
// Accept a semicolon after the name when parsing a module item fragment and
// leave file resolution to processing the output, if the item survives.
macro_rules! m { ($a:item) => { 7 } }
fn main(){println!("{}",m!(mod a;));}
