// Wrong accept, rustc syntax error (no number), expr fragment ending a match arm before + (changed, hunt 52463085068).
macro_rules! add { ($e:expr) => { match 10 { x => $e + x } } }
fn main() { println!("{}", add!({ 1 })); }
