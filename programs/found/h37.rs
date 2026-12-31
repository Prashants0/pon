// d: "method `overflowing_rem` is not supported", fix: use `overflowing_neg`, which takes no argument.
// rustc 1.100.1: prints `(1, false)`
// Tovi: exit 1: error[unknown-method]: method `overflowing_rem` is not supported on `i32`
// Place: the nearest name is offered without a look at the arguments.
fn main() { println!("{:?}", 5i32.overflowing_rem(2)); }
