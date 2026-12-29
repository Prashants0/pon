// Daemon: after the edit `f` still writes with the `write_fmt` of the trait; right is "QQ".
use std::fmt::Write;
struct X(String);
impl X { fn write_fmt(&mut self, _: std::fmt::Arguments<'_>) -> std::fmt::Result { self.0.push('Q'); Ok(()) } }
impl Write for X { fn write_str(&mut self, s: &str) -> std::fmt::Result { self.0.push_str(s); Ok(()) } }
fn f(x: &mut X) { write!(x, "a{}", 1).unwrap(); writeln!(x, "b").unwrap(); }
fn main() { let mut x = X(String::new()); f(&mut x); println!("{}", x.0); }
