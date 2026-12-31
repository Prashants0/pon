// Both debug and release: rustc rejects returning Self as static, Tovi accepts.
struct W<'a>{x:&'a str} impl<'a> W<'a>{fn f()->W<'static>{Self{x:"hi"}}}
fn main() {}
