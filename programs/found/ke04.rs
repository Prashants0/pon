// Both debug and release: rustc rejects a short lifetime on Some, Pon accepts.
fn f<'a>() -> Option<&'static str>{Some::<&'a str>("a")}
fn main() {}
