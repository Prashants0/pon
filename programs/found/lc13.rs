// Behavior both modes, sort_by_key side effects. Rust prints 231312, Tovi 232312.
fn main() { let mut v = vec![3,2,1]; v.sort_by_key(|x| { print!("{x}"); *x }); }
