// The same for derived `Debug`, collections, writers, and where a `fmt` gives up.
use std::fmt::{self, Debug, Display, Write}; use std::io::Write as _; use std::collections::*;
struct N(i32); impl Debug for N { fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result { print!("d"); if self.0 == 9 { return Err(fmt::Error) } write!(f, "D{}", self.0) } }
impl Display for N { fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result { print!("n"); f.pad("N") } }
#[derive(Debug)] struct S { a: N, b: Vec<(i32, N)> } #[derive(Debug)] enum E<T> { A(T), B { x: Box<E<T>>, y: [N; 2] } }
struct Try(S); impl Debug for Try { fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result { let r = self.0.fmt(f); write!(f, "[{:?}]", r)?; print!("+"); let r = f.debug_struct("X").field("s", &self.0).finish(); write!(f, "[{:?}]", r) } }
fn main() {
    let s = |n| S { a: N(1), b: vec![(1, N(n)), (2, N(3))] };
    println!("{:?}|{:#?}", s(2), s(2)); println!("{:?}", Try(s(9))); println!("{:#?}", Try(s(9))); println!("{:#?}", Try(s(2)));
    let e = E::B { x: Box::new(E::A(N(5))), y: [N(6), N(7)] }; println!("{e:?} {e:#?}");
    let mut o = std::io::stdout(); writeln!(o, "{e:?} {e:#?}").unwrap(); writeln!(o.lock(), "{:?}", Some(&e)).unwrap(); let mut b = std::io::BufWriter::new(vec![]); writeln!(b, "{e:?}{:#?}", s(1)).unwrap(); println!("\n{}", String::from_utf8(b.into_inner().unwrap()).unwrap());
    println!("{:?} {:#?}", BTreeMap::from([(1, N(1))]), HashMap::from([(1, N(1))])); println!("{:?} {:?} {:?}", VecDeque::from([N(1)]), LinkedList::from([N(1)]), std::rc::Rc::new(N(3)));
    println!("[{:>5}] [{:<4}] [{:^5}] {}", N(1), N(1), N(1), [N(1), N(2)].iter().map(|n| n.to_string()).collect::<String>()); let d: &dyn Debug = &e; println!("{d:?}"); let d: Box<dyn Display> = Box::new(N(1)); println!("{d:>3}{}", d);
    eprintln!("{:?} {:#?}", s(1), s(2)); let t = format!("{:#?}", s(2)); println!("{t}"); let r: &[N] = &[N(1), N(2)]; println!("{r:?} {:?} {:?}", &r, (N(1),)); let x: Option<Option<N>> = Some(Some(N(4))); println!("{x:?}{x:#?}");
}
