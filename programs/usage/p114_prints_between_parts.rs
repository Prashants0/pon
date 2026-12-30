// Each method of a `Formatter` has written its text before the next line of the program runs.
use std::fmt::{self, Debug, Display, Write}; use std::cell::RefCell; use std::rc::Rc;
struct A(i32); struct N; struct Z<T>(T);
impl Display for A { fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result { Display::fmt(&self.0, f)?; print!("."); Debug::fmt("t", f)?; print!("."); Display::fmt(&self.0, f)?; print!("."); f.pad_integral(true, "", "12")?; print!("."); f.write_char('c')?; print!("."); f.write_fmt(format_args!("{}", 1.5))?; print!("."); write!(f, "{:>4}{:?}", self.0, "x")?; print!("."); Display::fmt(&N, f)?; print!("."); Ok(()) } }
impl Debug for A { fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result { let mut d = f.debug_struct("A"); print!("."); d.field("a", &self.0); print!("."); d.field("b", &N); print!("."); d.finish()?; print!("."); f.debug_list().entries([1, 2].iter().map(|x| { print!("[{x}]"); x })).finish()?; print!("."); let mut m = f.debug_map(); m.key(&1); print!("."); m.value(&N); print!("."); m.finish()?; print!("."); let mut t = f.debug_tuple("T"); t.field(&1); print!("."); t.finish()?; print!("."); f.debug_set().entry(&N).finish()?; print!("."); Ok(()) } }
impl Display for N { fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result { print!("n"); f.write_str("N") } }
impl Debug for N { fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result { print!("d"); f.write_str("D") } }
impl<T: Debug> Debug for Z<T> { fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result { print!("z"); self.0.fmt(f)?; print!("z"); f.debug_tuple("Z").field(&self.0).finish() } }
#[derive(Debug)] enum E { A(N, i32), B { x: Rc<N>, y: RefCell<Option<N>> }, C }
struct W(String); impl fmt::Write for W { fn write_str(&mut self, s: &str) -> fmt::Result { print!("<{s}>"); self.0.push_str(s); Ok(()) } }
fn main() {
    println!("1 {} 2", A(1)); println!("1 {:?} 2", A(1)); println!("1 {:6} {:06.1}2", A(1), A(3));
    println!("1 {:?} {:?} {:?}", E::A(N, 1), E::B { x: Rc::new(N), y: RefCell::new(Some(N)) }, E::C);
    println!("{:?} {:?} {:?}", vec![N, N], (1, N, "a"), [Some(N), None]);
    println!("{:?} {:?}", Z(5), Z(vec![Some(N)])); println!("{}{}{}", N, 1, N); println!("{0}{0:>5}{1:?}", N, std::collections::BTreeMap::from([(1, N)]));
    let b: Box<dyn Display> = Box::new(A(4)); println!("{b} {}", &&N); let r: Result<N, N> = Err(N); println!("{r:?}");
    let mut w = W(String::new()); write!(w, "a{}b", N).unwrap(); println!("{}", w.0);
    eprintln!("1 {} 2 {:?}", A(1), vec![N]); assert_eq!(1, 1, "x{}", N); let s = N.to_string() + &format!("{:?}", vec![N]); println!("{s}");
    print!("{:?}", std::iter::once(1).map(|_| 1).collect::<Vec<_>>()); print!("{}", format_args!("{}{}\n", N, 2)); dbg!(Z(1));
    println!("{:w$.p$} {:?}", 1.5, N, w = 8, p = 2); println!("{}", String::from_utf8(vec![255]).unwrap_err()); std::io::Write::flush(&mut std::io::stdout()).unwrap();
}
