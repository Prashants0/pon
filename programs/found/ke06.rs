// Both debug and release: rustc rejects returning Self::N as static, Tovi accepts.
enum E<'a>{A(&'a str),N} impl<'a> E<'a>{fn f()->E<'static>{Self::N}}
fn main() {}
