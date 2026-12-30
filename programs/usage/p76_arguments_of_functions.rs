use std::fmt::{self, Display};
struct S(fn(&mut fmt::Formatter) -> fmt::Result);
impl Display for S { fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result { (self.0)(f) } }
struct Bad; impl Display for Bad { fn fmt(&self, _: &mut fmt::Formatter<'_>) -> fmt::Result { Err(fmt::Error) } }
fn main() { println!("{:>8}|{:08}|{:?}", format_args!("{}", 1), format_args!("{:4}", 2), format_args!("{}", "q")); println!("{}", S(|f| f.write_fmt(format_args!("{:?}", Some(1))))); let r = std::fmt::write(&mut String::new(), format_args!("{}", Bad)); println!("{r:?}"); println!("{}", 1); }
