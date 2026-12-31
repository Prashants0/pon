// ACCEPTED, rustc refuses (expected expression, found `stmt` metavariable): a stmt fragment as the value of a block. Tovi prints "2".
macro_rules! s { ($s:stmt) => { $s } }
fn main() { let a = 1; let x = { s!(a + 1) }; println!("{x}"); }
