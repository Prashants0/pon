// ACCEPTED, rustc refuses (cannot subtract `{integer}` from `()`): the call m!() is an operand, Tovi puts the text `{} - 1` there. Tovi prints "-1".
// Same family, all accepted: body `{}` in m!()(3); an empty body in m!() - 1, [m!()[0]] and `{ m!() }`.
macro_rules! m { () => { {} } }
fn t() -> i32 { m!() - 1 }
fn main() { println!("{}", t()); }
