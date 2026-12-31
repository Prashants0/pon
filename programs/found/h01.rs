// a/b: memory of a freed String is read.
// rustc 1.100.1: refuses: error[E0597]: `s` does not live long enough
// Tovi: prints `\x05`
// Place: check/call.rs `probe` and flow/generic.rs: a trait is kept as Trait{of, args} with type arguments only, so the lifetime arguments of `S<'a>` are tied to nothing.
trait S<'a> { fn g(self) -> &'a String; }
impl<'a> S<'a> for &'a String { fn g(self) -> &'a String { self } }
fn main() { let r; { let s = String::from("q"); r = (&s).g(); } println!("{r}"); }
