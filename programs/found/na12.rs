// False syntax error, valid Rust (no code): disabled cfg(test) body has a balanced macro invocation with an invalid expression. Fuzz edits 52468456204.
#[cfg(test)]
mod tests { #[test] fn f() { assert_eq!(() (as) ()) } }
fn main() {}
