// rustc (debug & -O): error[E0507] cannot move out of `a.v` which is behind a mutable reference; Tovi (debug & --release): accepts and prints "[3, 4]".
struct A<'a> { v: &'a mut Vec<i32> }
fn bad(a: &mut A<'_>) {
    let mut c = || { for x in a.v { *x += 1; } };
    c();
    c();
}
fn main() {
    let mut v = vec![1, 2];
    let mut a = A { v: &mut v };
    bad(&mut a);
    println!("{:?}", v);
}
