// 5d7d86ac1. Debug builds both panic with "attempt to negate with overflow".
// rustc 1.100.1 locates it in core/src/ops/arith.rs. Tovi blames the user's
// expression. Both release builds print -2147483648. At lower.rs K::Neg,
// preserve reference forwarding so neg_expr reports a library panic here.
fn main() {
    let x = -&-2147483648;
    println!("{x:?}");
}
