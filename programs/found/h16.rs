// a: `a[i] += v` with a type parameter evaluates the right side first.
// rustc 1.100.1: prints `left right`
// Tovi: prints `right left`
// Place: lower.rs K::AssignOp takes the order of plain numbers for an instance of a generic function; Rust calls add_assign, left side first.
use std::ops::AddAssign;
fn t(s: &str) -> usize { print!("{s} "); 0 }
fn g<T: AddAssign + Copy>(a: &mut [T], x: T) { a[t("left")] += { t("right"); x }; }
fn main() { g(&mut [5], 3); println!(); }
