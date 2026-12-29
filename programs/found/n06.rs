// Shift overflow in flow/regions.rs:340 (a closure that returns its argument with a longer lifetime); found by the search on GitHub.
// rustc refuses: lifetime may not live long enough.
struct W<'a, 'l> { f: Box<dyn Fn(&'_ &'l str) -> &'a &'l str + 'a> }
fn mk<'a, 'l>() -> W<'a, 'l> { W { f: Box::new(|x| x) } }
fn main() { println!("{}", (mk().f)(&"a")); }
