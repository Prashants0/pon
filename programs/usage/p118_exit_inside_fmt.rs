// The same for a program that ends inside of a `fmt`.
fn main() { println!("a{}b", std::fmt::from_fn(|f| { f.write_str("x\ny")?; std::process::exit(3) })); }
