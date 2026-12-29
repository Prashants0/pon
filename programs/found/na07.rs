// Wrong accept E0506, compound assignment with borrowed RHS uses operator trait and reserves the LHS borrow before RHS. Fuzz edits hunt 52465810246.
fn main() { let mut x = 1; x += { x = 5; &1 }; }
