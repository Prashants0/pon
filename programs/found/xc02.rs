// Fault (High, older: also in tovi44 and tovi48): the same as xc01 for `&dyn Trait` with an `impl PartialEq for dyn
// Trait`: inside an Option, tuple or Vec the implementation is not asked. Two values of one type are always equal.
// Place: crates/tovi_front/src/lower/own.rs:577 (equal); order and hash_value in lower/known.rs take the same way
// How to see it: tovi build xc02.rs -o p && ./p     (debug and --release)
// expected (rustc): "false false false"      got: "false true true"
trait Shape { fn area(&self) -> i32; }
struct A(i32);
impl Shape for A { fn area(&self) -> i32 { self.0 } }
impl PartialEq for dyn Shape { fn eq(&self, o: &dyn Shape) -> bool { self.area() == o.area() } }
fn main() {
    let (x, y) = (A(1), A(2));
    let (p, q): (&dyn Shape, &dyn Shape) = (&x, &y);
    println!("{} {} {}", p == q, Some(p) == Some(q), vec![p] == vec![q]);
}
