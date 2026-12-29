// rustc refuses this: at the start of a statement or of the value of a match arm, a block after `..` ends the operand,
// so only `.` or `?` may follow it. Pon accepts it and reads `..({ x } * 2)`; pon67 does it too.
fn main() {
    let x = 1;
    .. { x } * 2;
}
