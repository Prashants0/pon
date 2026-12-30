use std::fmt::{self, Display};
fn list<T: Display>(v: &[T]) -> impl Display + '_ { fmt::from_fn(move |f| { for (i, x) in v.iter().enumerate() { if i > 0 { f.write_str("; ")? } x.fmt(f)? } Ok(()) }) }
fn wrap<F: Fn(&mut fmt::Formatter<'_>) -> fmt::Result>(g: F) -> String { let w = fmt::from_fn(g); format!("{w}|{w:?}|{}", &w) }
struct Tree { v: i32, kids: Vec<Tree> }
impl Tree { fn show<'a>(&'a self, depth: usize) -> impl Display + 'a { fmt::from_fn(move |f| { writeln!(f, "{:depth$}{}", "", self.v)?; for k in &self.kids { k.line(f, depth + 2)? } Ok(()) }) } fn line(&self, f: &mut fmt::Formatter<'_>, depth: usize) -> fmt::Result { writeln!(f, "{:depth$}{}", "", self.v)?; for k in &self.kids { k.line(f, depth + 2)? } Ok(()) } }
fn main() {
    println!("{}", list(&[1.5, 2.0])); println!("{:.2}", list(&[1.5, 2.0])); println!("{}", wrap(|f| write!(f, "{}{}", 1, 'c')));
    let t = Tree { v: 1, kids: vec![Tree { v: 2, kids: vec![] }, Tree { v: 3, kids: vec![Tree { v: 4, kids: vec![] }] }] }; print!("{}", t.show(0));
    let u: Vec<Result<char, _>> = char::decode_utf16([0x41, 0xd800]).collect(); println!("{u:?}"); println!("{:?}", char::decode_utf16([0x41u16, 0xd800]).size_hint());
    let s = fmt::from_fn(|f| { if f.alternate() { f.write_str("alt") } else { f.pad("x") } }); println!("{s:#} {s:>4} {s:#?}"); println!("{}", s.to_string());
}
