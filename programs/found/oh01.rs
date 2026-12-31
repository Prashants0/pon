// rustc refuses this: at the start of a statement or of the value of a match arm, a block after `..` ends the operand,
// so only `.` or `?` may follow it. Tovi accepted it and read `..({ x } * 2)`.
fn main() {
    let x = 1;
    .. { x } * 2;
}
