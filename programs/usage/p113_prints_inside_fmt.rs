// What a `fmt` prints itself stands between the pieces of the text around it.
use std::fmt; use std::io::Write;
struct A(i32); struct N; struct F2;
impl fmt::Display for A { fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result { print!("<"); write!(f, "x{}", self.0)?; print!(">"); f.write_str("y")?; println!("|"); f.pad("p")?; helper(); Ok(()) } }
fn helper() { println!("help {}", N); std::io::stdout().write_all(b"io").unwrap(); }
impl fmt::Display for N { fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result { print!("[n]"); f.write_str("N") } }
impl fmt::Debug for N { fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result { print!("[d]"); f.write_str("D") } }
#[derive(Debug)] struct S { a: N, b: Vec<N> }
fn main() {
    println!("a{}b", A(1)); print!("{:>5}{}c\n", A(2), A(3));
    println!("{:?}", S { a: N, b: vec![N, N] });
    println!("{:#?}", S { a: N, b: vec![N, N] });
    let s = format!("q{}", N); println!("{s}");
    println!("{} {}", N.to_string(), N);
    let mut o = std::io::stdout().lock(); writeln!(o, "w{}w", N).unwrap(); drop(o);
    write!(std::io::stdout(), "w{}w\n", A(9)).unwrap();
    println!("{} {}", 1, format_args!("z{}", N));
}
