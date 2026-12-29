// WRONG ACCEPT: `&a` with `a: &mut [i32; 3]` or `&[i32; 3]` as `&[i32]`: a coercion dereferences or makes a slice, never both (rustc E0308); found by the search on GitHub.
fn show(v: &[i32]) { println!("{}", v.len()); }
fn main() { let a = &mut [1, 2, 3]; a[1] += 7; show(&a); let b = &[1, 2]; show(&b); }
