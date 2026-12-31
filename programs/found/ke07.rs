// Both debug and release: rustc rejects the written lifetime in H, Tovi accepts.
struct H<T>{x:T} fn f<'a>()->H<&'static str>{H::<&'a str>{x:"hi"}}
fn main() {}
