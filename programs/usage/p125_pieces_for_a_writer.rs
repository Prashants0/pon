// What a writer of the program is given, piece by piece: every write_str is seen, and a refused one ends it.
use std::fmt::{self, Debug, Display, Write};
struct Parts { all: Vec<String>, left: usize }
impl Write for Parts { fn write_str(&mut self, s: &str) -> fmt::Result { self.all.push(s.to_string()); if self.left == 0 { return Err(fmt::Error) } self.left -= 1; Ok(()) } }
#[derive(Debug, Clone, Default)] struct Unit;
#[derive(Debug, Clone, Default)] struct Pair(i32, Unit);
#[derive(Debug, Clone, Default)] struct Named { a: u8, text: String, inner: Option<Pair>, list: Vec<(char, f64)> }
#[derive(Debug, Clone)] enum Kind { Empty, One(&'static str), Two { x: i64, y: Box<Named> } }
fn show(x: fmt::Arguments<'_>) {
    let mut p = Parts { all: vec![], left: usize::MAX }; let r = p.write_fmt(x); println!("{:?} {r:?}", p.all);
    // Refused at each place in turn: how much came, and that the error arrives.
    let n = p.all.len(); let mut ends = vec![];
    for left in 0..n { let mut q = Parts { all: vec![], left }; let r = q.write_fmt(x); ends.push((q.all.len(), r.is_err())); }
    println!("{ends:?}");
}
fn both<T: Debug>(x: T) { show(format_args!("{x:?}")); show(format_args!("{x:#?}")); show(format_args!("<{x:5?}|{x:#05.1?}>")); }
fn plain<T: Display>(x: T) { show(format_args!("{x}")); show(format_args!("{x:>8}{x:<3}.")); }
fn main() {
    both(Unit); both(Pair(-4, Unit)); both(Kind::Empty); both(Kind::One("a\"\n"));
    let named = Named { a: 7, text: "é\t".into(), inner: Some(Pair(1, Unit)), list: vec![('x', 1.0), ('\'', 1e300)] };
    both(named.clone()); both(Kind::Two { x: i64::MIN, y: Box::new(named) });
    both([1.5f32, 100.0, f32::NAN]); both((1u128, -2i128)); both("a".parse::<i32>()); both("x".parse::<f64>()); both(std::path::Path::new("a/\"b"));
    both(std::collections::BTreeMap::from([(1, "x"), (2, "y")])); both(Some(())); both([[0u8; 2]; 2]);
    plain(3); plain(-7i64); plain('c'); plain("text"); plain(true); plain(2.50); plain(100.0f32); plain("a".parse::<u8>().unwrap_err());
    show(format_args!("{:#x} {:08b} {:+} {:e} {:#010x}", 255, 5, 3, 1234.5, 16)); show(format_args!("")); show(format_args!("{}{}", "", ""));
}
