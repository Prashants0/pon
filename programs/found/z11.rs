// rustc --edition=2024 (debug and -O): exits 0, prints "true".
// Pon: compile error[missing-trait]: `?` cannot turn `VarError` into `Box<dyn Error>`.
// crates/pon_front/src/process.pon:36 omits Display and Error impls for VarError.
use std::env;
use std::error::Error;
fn f() -> Result<String, Box<dyn Error>> { Ok(env::var("PON_MISSING_VAR")?) }
fn main() { println!("{}", f().is_err()); }
