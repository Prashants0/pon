// Both debug and release: rustc rejects returning Self as static, Pon accepts.
struct W<'a>{x:&'a str} impl<'a> W<'a>{fn f()->W<'static>{Self{x:"hi"}}}
fn main() {}
