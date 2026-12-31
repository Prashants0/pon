// WRONG ACCEPT (low, old; found by the public hunt, seed 262000).
// rustc: expected one of `.`, `;`, `?`, or `}`, found `*`. Tovi: accepted.
// At the start of a statement the block after `..` or `..=` ends the operand; after `let r =` it is right.
fn main() { let x = 1; .. { x } * 2; }
