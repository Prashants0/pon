use std::fmt; use fmt::Write; struct Out; impl fmt::Write for Out { fn write_str(&mut self, s: &str) -> fmt::Result { println!("<{s}>"); Ok(()) } }
fn main() { let mut o = Out; write!(o, "a").unwrap(); }
