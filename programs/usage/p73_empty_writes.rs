use std::fmt::{self, Display, Write}; use std::io::{self, Write as W2, BufWriter};
struct U(String); impl Write for U { fn write_str(&mut self, s: &str) -> fmt::Result { self.0 += &format!("<{s}>"); Ok(()) } }
struct E0; impl Display for E0 { fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result { write!(f, "") } }
struct E1; impl Display for E1 { fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result { write!(f, "{}", "") } }
struct E2; impl Display for E2 { fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result { f.write_fmt(format_args!("")) } }
struct E3; impl Display for E3 { fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result { let e = ""; write!(f, "{e}")?; write!(f, "{}", E0)?; writeln!(f) } }
struct C(Vec<usize>); impl io::Write for C { fn write(&mut self, b: &[u8]) -> io::Result<usize> { self.0.push(b.len()); Ok(b.len()) } fn flush(&mut self) -> io::Result<()> { Ok(()) } }
fn main() {
    let mut u = U(String::new()); write!(u, "").unwrap(); u.0 += "1 "; write!(u, "{}", "").unwrap(); u.0 += "2 "; write!(u, "{}", E0).unwrap(); u.0 += "3 "; write!(u, "{}", E1).unwrap(); u.0 += "4 "; write!(u, "{}", E2).unwrap(); u.0 += "5 "; write!(u, "{}", E3).unwrap(); u.0 += "6 ";
    write!(u, "{}", format_args!("")).unwrap(); u.0 += "7 "; let e = String::new(); write!(u, "{e}").unwrap(); println!("{}", u.0);
    let mut c = C(vec![]); write!(c, "").unwrap(); c.write_fmt(format_args!("")).unwrap(); write!(c, "{}", E0).unwrap(); write!(c, "{}", E3).unwrap(); println!("{:?}", c.0);
    let mut b = BufWriter::with_capacity(4, C(vec![])); write!(b, "").unwrap(); write!(b, "{}", E3).unwrap(); b.write_fmt(format_args!("abc{}", 12345)).unwrap(); b.flush().unwrap(); println!("{:?}", b.get_ref().0);
}
