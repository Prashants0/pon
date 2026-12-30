use std::fmt::Arguments;
struct L { n: u32 }
impl L { fn log(&mut self, a: Arguments) { self.n += 1; println!("{} {}", self.n, a) } }
macro_rules! log { ($l:expr, $($a:tt)*) => { $l.log(format_args!($($a)*)) } }
fn st() -> Arguments<'static> { format_args!("const") }
fn main() { let mut l = L { n: 0 }; log!(l, "a{}", 1); log!(l, "b"); println!("{}", st()); let s = String::from("z"); let v = vec![1, 2]; log!(l, "{s} {v:?} {}", v.len()); let o: Option<Arguments> = Some(format_args!("{}", 3)); println!("{:?}", o); }
