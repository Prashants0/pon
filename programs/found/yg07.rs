// Fault (Low): accepts invalid Rust: a trait with a lifetime parameter named without it, in an `impl` head or a bound.
// Older than the reviews (8c621ecf, a5860785 and 64ac2c8d). 64ac2c8d refuses a wrong number of lifetimes, but lets none at all pass.
// Place: crates/tovi_front/src/traits.rs, `if given > 0 && given != lives` (64ac2c8d): none given is right only where Rust lets a
// hidden lifetime be left out: `dyn S`, paths in expressions. Not in `impl S for ..` and `T: S`.
// How to see it: tovi check yg07.rs
// expected (rustc): error[E0726]: implicit elided lifetime not allowed here; error[E0106]: missing lifetime specifier     got: accepted
trait S<'a> { fn g(&self) -> i32 { 1 } }
impl S for u8 {}
fn f<T: S>(t: T) -> i32 { t.g() }
fn main() { println!("{}", f(5u8)); }
