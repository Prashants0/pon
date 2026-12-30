// Text that is only made when it is asked for: `format_args!`, `fmt::from_fn`, and who is handed them.
use std::fmt::{self, Arguments, Debug, Display, Write as _};
use std::io::{self, Write as _};
#[derive(Debug, Clone, Copy, PartialEq, PartialOrd)] enum Level { Error, Warn, Info }
trait Log { fn log(&self, level: Level, args: Arguments<'_>); fn on(&self, l: Level) -> bool { l <= Level::Warn } }
struct Out { prefix: &'static str }
impl Log for Out { fn log(&self, level: Level, args: Arguments<'_>) { if self.on(level) { println!("{} {:?}: {}", self.prefix, level, args) } } }
macro_rules! log { ($l:expr, $v:expr, $($arg:tt)+) => { $l.log($v, format_args!($($arg)+)) } }
macro_rules! error { ($l:expr, $($arg:tt)+) => { log!($l, Level::Error, $($arg)+) } }
macro_rules! one { ($f:literal $(, $a:expr)* $(,)?) => { format_args!($f $(, $a)*).to_string() } }
macro_rules! ex { ($f:expr) => { format_args!("{}", $f) } }
struct Loud(i32); impl Display for Loud { fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result { eprintln!("[formatting {}]", self.0); write!(f, "L{}", self.0) } }
struct Matrix { rows: Vec<Vec<f64>> }
impl Display for Matrix { fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result { for (i, r) in self.rows.iter().enumerate() { if i > 0 { f.write_str("\n")? } for x in r { f.write_fmt(format_args!("{x:>8.2}"))? } } Ok(()) } }
impl Matrix { fn head(&self) -> String { fmt::format(format_args!("{}x{} {self}", self.rows.len(), self.rows[0].len())) } }
struct Upper(String); impl fmt::Write for Upper { fn write_str(&mut self, s: &str) -> fmt::Result { self.0.push('<'); self.0.push_str(&s.to_uppercase()); self.0.push('>'); Ok(()) } }
struct Count(usize); impl io::Write for Count { fn write(&mut self, b: &[u8]) -> io::Result<usize> { self.0 += b.len(); print!("({})", b.len()); Ok(b.len()) } fn flush(&mut self) -> io::Result<()> { Ok(()) } }
struct Own(Vec<String>); impl Own { fn write_fmt(&mut self, a: Arguments) { self.0.push(match a.as_str() { Some(s) => format!("lit {s}"), None => a.to_string() }) } }
fn pass<'a>(a: Arguments<'a>) -> Arguments<'a> { a }
fn text(a: impl Display) -> String { format!("[{a:>10}]") }
fn try_it(s: &str) -> Result<i32, std::num::ParseIntError> { println!("{}", format_args!("{}", s.parse::<i32>()? + 1)); Ok(1) }
fn main() {
    let o = Out { prefix: "app" };
    let name = "bob"; let n = 3;
    error!(o, "{name} has {} of {n:>3}", n + 1); error!(o, "plain {{}}"); log!(o, Level::Info, "{}", Loud(1)); log!(o, Level::Warn, "{} {}", Loud(2), Loud(3)); log!(&o as &dyn Log, Level::Warn, "{:?}", vec![1, 2],);
    println!("{} {}", one!("a{}b{}", 1, "x"), one!("{0}-{0:?}", 'c')); println!("{}", ex!("lit")); println!("{}", ex!(n * 2));
    let m = Matrix { rows: vec![vec![1.0, 2.5], vec![3.25, 4.0]] }; println!("{}\n{}", m, m.head());
    let mut u = Upper(String::new()); write!(u, "a{}b{:>4}", 1, "x").unwrap(); u.write_fmt(format_args!("a{}b{:>4}c{}", 1, "x", 'q')).unwrap(); u.write_fmt(format_args!("lit")).unwrap(); u.write_fmt(format_args!("")).unwrap(); println!("{}", u.0);
    let mut c = Count(0); write!(c, "ab{}", 5).unwrap(); c.write_fmt(format_args!("ab{}{:?}", n, name)).unwrap(); println!(" {}", c.0);
    let mut w = Own(vec![]); write!(w, "x"); write!(w, "{}", 5); write!(w, "{}{:?}", n, name); w.write_fmt(format_args!("{}y", "x")); write!(w, ""); println!("{:?}", w.0);
    println!("{}", text(format_args!("{}", 1))); println!("{}", pass(format_args!("{} {}", n, String::from("t"))));
    println!("{:?} {:?}", try_it("4"), try_it("x"));
    let v = vec![String::from("a"), String::from("b")]; for (i, s) in v.iter().enumerate() { let a = format_args!("{i}:{s}"); let b = format_args!("<{a}|{a:?}>"); println!("{b}"); }
    let mut k = 0; println!("{} {}", format_args!("{}", { k += 1; k }), format_args!("{}", { k += 1; k }));
    let d: &dyn Debug = &format_args!("{:?}", Some(1)); println!("{d:?} {d:#?}"); println!("{:#?}", Some(format_args!("{}", "in")));
    println!("{}", format_args!("{:1$} {3:.2$} {name:?}", 5, 7, 2, 1.23456, name = "z"));
    let f = |a: Arguments| a.to_string().len(); println!("{}", f(format_args!("{:05}", 42)));
    io::stdout().write_fmt(format_args!("{}\n", n)).unwrap(); writeln!(io::stdout(), "{}", format_args!("{n}!")).unwrap();
    let s = { let x = 5; format_args!("{x}").to_string() }; println!("{s}"); std::io::stderr().write_fmt(format_args!("err {}\n", 1)).unwrap();

    if n == 3 { panic!("{} {}", format_args!("p{}", n), 1) }
}
