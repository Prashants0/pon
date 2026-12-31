// a: `tovi test`: every test that returns a `Result` is killed by signal 11, also when it gives `Ok(())` at once ("usually a stack overflow", which it is not).
// rustc 1.100.1 --test: 1 passed; 0 failed
#[test]
fn simple() -> Result<(), String> { Ok(()) }
fn main() {}
