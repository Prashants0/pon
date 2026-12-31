// Tovi refuses: "`?` cannot turn the error `ParseIntError` into the `Box<dyn Error + Send + Sync>`", and there is
// no `From<&str>` or `From<String>` for it either.
// Right (rustc 2024): valid, prints "invalid digit found in string", "empty", "too big: 300".
// This is the usual error type of programs with threads. Without `+ Send + Sync` Tovi accepts it.
// `Box<dyn Error + Send + Sync>` as the error of a function called with `?` in one that returns `Box<dyn Error>`
// is an error in rustc, too (E0277), so that side is right.
use std::error::Error;
type Fault = Box<dyn Error + Send + Sync>;
fn small(s: &str) -> Result<u8, Fault> {
    if s.is_empty() {
        return Err("empty".into());
    }
    let n: i32 = s.parse()?;
    if n > 255 {
        Err(format!("too big: {n}"))?;
    }
    Ok(n as u8)
}
fn main() {
    for s in ["x", "", "300"] {
        println!("{}", small(s).unwrap_err());
    }
}
