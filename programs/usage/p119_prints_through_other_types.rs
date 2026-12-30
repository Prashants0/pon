// Formatters handed on, objects, widths, and a `fmt` that prints itself.
use std::fmt; use std::cell::{Cell, RefCell}; use std::io::Write;
struct T { n: Cell<i32> } impl fmt::Display for T { fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result { self.n.set(self.n.get() + 1); if self.n.get() < 4 { println!("deep {}", self); } write!(f, "t{}", self.n.get()) } }
struct R(RefCell<Vec<String>>); impl fmt::Display for R { fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result { self.0.borrow_mut().push(format!("{}", self.0.borrow().len())); for x in self.0.borrow().iter() { write!(f, "{x:>3}")?; print!("^"); } Ok(()) } }
struct Big(usize); impl fmt::Display for Big { fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result { for i in 0..self.0 { write!(f, "{i} ")?; if i % 1000 == 0 { print!("#"); } } Ok(()) } }
struct Id<'a, T: ?Sized>(&'a T); impl<T: fmt::Display + ?Sized> fmt::Display for Id<'_, T> { fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result { print!("<"); let r = self.0.fmt(f); print!(">"); r } }
impl fmt::Debug for Id<'_, str> { fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result { print!("<"); let r = fmt::Debug::fmt(self.0, f); print!(">"); r } }
#[derive(Debug)] struct G<T, U: ?Sized> { t: T, u: Box<U> } #[derive(Debug)] struct Unit; #[derive(Debug)] struct Tup(i32, Id2); struct Id2; impl fmt::Debug for Id2 { fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result { print!("~"); f.debug_struct("Id2").finish()?; print!("~"); f.debug_tuple("").field(&1).finish()?; print!("~"); f.debug_tuple("E").finish()?; print!("~"); f.debug_list().finish()?; f.debug_map().finish()?; print!("~"); f.debug_map().entries([(1, Unit), (2, Unit)]).finish() } }
impl fmt::LowerHex for Id2 { fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result { print!("h"); fmt::LowerHex::fmt(&255, f)?; print!("h"); write!(f, "{:e}", 1500.0)?; print!("h"); f.write_fmt(format_args!("{:?}{}", Id2, 1)) } }
fn main() {
    let t = T { n: Cell::new(0) }; println!("top {}", t); println!("{} {}", t, t);
    println!("r {}", Id("abc")); println!("r {:>6}|{:.1}|{:?}|{:5?}", Id("abc"), Id("abc"), Id("a\"b"), Id("q")); println!("{:08.3}|{:+}|{:<5}|{:^7}|", Id(&1.5), Id(&3), Id(&'c'), Id(&true)); println!("{}", Id(&Id(&Id("in"))));
    println!("{:?} {:#?}", G { t: Tup(1, Id2), u: Box::new([Tup(2, Id2)]) as Box<[Tup]> }, G { t: Tup(1, Id2), u: Box::new([Tup(2, Id2)]) as Box<[Tup]> }); println!("{:x} {:#x} {:#06x}", Id2, Id2, Id2);
    print!("{}", Big(3000)); println!(); let r = Id(&Big(2)).to_string(); println!("{r}"); let mut o = std::io::stdout().lock(); write!(o, "{:?}{}\n", Id2, Id(&5)).unwrap(); o.flush().unwrap(); eprintln!("{:#?}|{}", Tup(1, Id2), Id("err"));
    let v: Vec<Box<dyn fmt::Display>> = vec![Box::new(Id(&1)), Box::new(T { n: Cell::new(3) })]; for x in &v { println!("{x} {x:>4}"); } println!("{:?}", (Id("k"), [Id("l")], Some(Id("m")), Ok::<Id<str>, ()>(Id("n"))));
    println!("{}", R(RefCell::new(vec!["a".into(), "b".into()])));
}
