// Both debug and release: rustc accepts a static closure taking a nonstatic argument, Pon rejects borrowed-too-short.
fn f<'a>()->impl Fn(&'a str)+'static {|_|{}}
fn main() {}
