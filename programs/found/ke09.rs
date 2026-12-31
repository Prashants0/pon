// Both debug and release: rustc accepts a static closure returning a literal, Tovi rejects borrowed-too-short.
fn f<'a>()->impl Fn()->&'a str+'static {||"a"}
fn main() {}
