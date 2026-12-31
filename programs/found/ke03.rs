// Both debug and release: rustc rejects a short lifetime on None, Tovi accepts.
fn f<'a>() -> Option<&'static str>{None::<&'a str>}
fn main() {}
