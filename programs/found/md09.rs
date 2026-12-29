// rustc --edition=2024: error[E0391]: cycle detected when expanding type alias.
// Pon before step 1 of the files: hung or gave an internal error.
type A = B;
type B = A;
fn main() { let _x = A(4); }
