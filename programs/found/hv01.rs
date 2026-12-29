// Wrong accept E0107 (older: also in 1c0cef3a): a trait of the library is given a lifetime that it does not have. The same for Display, From, `dyn Display<'a>` and `impl<'a> Clone<'a> for A`. From changed on GitHub, run 52472100215.
fn f<'a, T: Clone<'a>>(t: T) {}
fn main() { f(1); }
