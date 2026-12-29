type Outcome<T> = Result<T, String>;
#[test]
fn works() -> Outcome<()> { Ok(()) }
fn main() -> Outcome<()> { println!("ok"); Ok(()) }
