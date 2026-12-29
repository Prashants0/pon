// ACCEPTED, rustc refuses (E0531, cannot find `q`): a path fragment as a pattern is never a new name. Pon BINDS q, so the arm always hits
// and a misspelt constant goes unseen. Pon prints "eq".
macro_rules! s { ($l:path) => { match 2 { $l => "eq" } } }
fn main() { println!("{}", s!(q)); }
