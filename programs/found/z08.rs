// rustc --edition=2024 (debug and -O): exits 0, prints "ok".
// Tovi: compile error[bad-main]: `main` takes no parameters, and returns nothing or a `Result<(), E>`.
// crates/tovi_front/src/scan.rs:446 checks raw syntax `a.name.ends_with("::Result")`, rejecting `use std::io::Result` and type aliases.
use std::io::Result;
fn main() -> Result<()> {
    println!("ok");
    Ok(())
}
