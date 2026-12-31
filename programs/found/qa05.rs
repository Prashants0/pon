// PANIC AT ANOTHER LINE. An operator written in the macro belongs to the call: rustc says 8:5, Tovi 9:9 (the first operand).
// Right only if the operator is the second token of the expansion (macros.rs, `operator(token(&expanded, 1))`); wrong after a `let`, in an
// argument, after another operator, in a block, in a struct, through a second macro, for `+=` and in a function the macro makes.
macro_rules! div { ($a:expr, $b:expr) => {{ let q = $a / $b; q }} }
fn main() {
    let z = std::env::args().count() as i32 - 1;
    let r =
    div!(
        7,
        z);
    println!("{r}");
}
