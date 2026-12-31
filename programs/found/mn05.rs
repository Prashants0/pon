// HIGH compiler panic. rustc 2024 debug and -O run successfully with no output.
// Tovi debug and --release exit 2 with internal-error, index out of bounds (len 0).
// crates/tovi_front/src/macros.rs:254 indexes ts[0] when the 86th expansion is
// empty at nest 257. Return early for an empty slice or use the enclosing call span
// for the depth diagnostic. The recursion limit itself has not been reached.
macro_rules! m {
    () => { };
    ($x:tt $($tail:tt)*) => {{{ m!($($tail)*); }}};
}
fn main() { m!(x x x x x x x x x x x x x x x x x x x x x x x x x x x x x x x x x x x x x x x x x x x x x x x x x x x x x x x x x x x x x x x x x x x x x x x x x x x x x x x x x x x x x ); }
