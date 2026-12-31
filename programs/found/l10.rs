// a: WRONG RESULT, debug and --release: a method with `self` by value on a `&T` that a call has just given reads other memory (Copy types; a variable in between, or `(*pick(&v)).sum()`, is right).
// rustc 1.100.1: prints `56`; Tovi prints a different number in every run
#[derive(Clone, Copy)]
struct P { a: i64, b: i64 }
impl P { fn sum(self) -> i64 { self.a * 10 + self.b } }
fn pick(v: &[P]) -> &P { &v[0] }
fn main() {
    let v = [P { a: 5, b: 6 }];
    println!("{}", pick(&v).sum());
}
