use std::fmt;
struct P(i32);
impl fmt::Display for P { fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result { f.write_fmt(format_args!("<{}>", self.0)) } }
fn log(level: u8, args: fmt::Arguments<'_>) { println!("[{level}] {args}") }
fn show(a: &fmt::Arguments) -> String { a.to_string() }
macro_rules! info { ($($t:tt)*) => { log(1, format_args!($($t)*)) } }
fn main() {
    println!("{}", format_args!("{} {:?}", 1, "a\n"));
    log(3, format_args!("x = {}, {:>5}|{:<5}|{:^5}|", P(4), 1, 2, 3));
    info!("plain"); info!("{} {name}", 1.5, name = "n");
    let x = 7; let s = String::from("text");
    let a = format_args!("{x} {s:?} {:.2}", 1.0f64);
    println!("{a} {a:?} {:>20}|", a);
    println!("{}", show(&a)); println!("{}", show(&format_args!("{}", P(1))));
    println!("{}", fmt::format(format_args!("{}-{}", 1, P(2))));
    println!("{:?} {:?}", format_args!("abc").as_str(), format_args!("{x}").as_str());
    let c = a; println!("{} {}", c, a);
    let mut t = String::new(); fmt::write(&mut t, format_args!("{:03}", 5)).unwrap(); fmt::Write::write_fmt(&mut t, format_args!("{}", P(9))).unwrap(); println!("{t}");
    eprintln!("{}", format_args!("e"));
    std::io::Write::write_fmt(&mut std::io::stdout(), format_args!("{}\n", 5)).unwrap();
    let r: Result<i32, String> = Err("no".into()); let v = r.unwrap_or_else(|e| { println!("{}", format_args!("got {e}")); 0 }); println!("{v}");
    for i in 0..3 { let a = format_args!("{:>1$}", i, i + 2); println!("{a}"); }
}
