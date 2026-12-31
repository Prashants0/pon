// HIGH | CRASH (stack overflow, exit 134): endless recursion through `concat!` resets depth to 0 in `Expander::builtin`; rustc exits 1 with recursion limit error | crates/tovi_front/src/macros/builtins.rs:30,42-62
macro_rules! a { () => { concat!(a!()) } }
fn main() {
    println!("{}", a!());
}
