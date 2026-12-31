// d: `parse()` whose type comes from the assignment, with a closure that takes `&dyn Display`; with `parse::<u32>()` it works.
// rustc 1.100.1: prints `Err("bad: invalid digit found in string") Ok(7)`; Tovi: error[type-mismatch]: expected `dyn Display`, found `std::num::ParseIntError`
use std::fmt::Display;
fn parse(s: &str) -> Result<u32, String> {
    let bad = |e: &dyn Display| format!("bad: {e}");
    let n: u32 = s.parse().map_err(|e| bad(&e))?;
    Ok(n)
}
fn main() { println!("{:?} {:?}", parse("x"), parse("7")); }
