// rustc --edition=2024 (debug and -O): prints `42`.
// Tovi (debug and --release): exit 1, `error[missing-lifetime]: the result of \`Fn(..)\` has a lifetime, and nothing says which one`.
// (Also `fn call(f: &dyn Fn(&str) -> Box<dyn T>)` with `let f: Box<dyn Fn(&str) -> Box<dyn T>>` fails with
// `a dyn Fn(&str) -> Box<dyn T> does not turn into a dyn Fn(&str) -> Box<dyn T>`.)
// Place: crates/tovi_front/src/written.rs:502 and types.rs:1129 (`filled` treats `Box<dyn T>` as elided `ANON` instead of `'static`).
trait T { fn v(&self) -> i32; }
struct S(i32);
impl T for S { fn v(&self) -> i32 { self.0 } }
fn main() {
    let f: Box<dyn Fn(i32) -> Box<dyn T>> = Box::new(|x| Box::new(S(x)));
    println!("{}", f(42).v());
}
