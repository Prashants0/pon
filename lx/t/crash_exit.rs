fn main() -> Result<(), std::num::ParseIntError> { let n: i32 = std::env::args().nth(1).unwrap().parse()?; println!("{n}"); if n == 2 { std::fs::read("nope").unwrap(); } Ok(()) }
