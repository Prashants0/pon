// Wrong accept E0506, arithmetic on a borrowed left operand followed by assignment in right operand, fuzz edits 52467170238.
fn main() { let mut x = 1; x = &x + { x = 10; x } + x; }
