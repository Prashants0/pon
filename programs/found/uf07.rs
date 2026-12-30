// Arguments at the end of a block go away last to first.
struct G(i32); impl Drop for G { fn drop(&mut self) { println!("d{}", self.0); } }
fn t(n: i32) -> i32 { if n == 0 { panic!("t") } 1 }
fn g(n: i32, i: i32) -> G { t(n); G(i) }
fn f(a: G, b: &G, c: G) {} fn h(n: i32) { f(G(1), &G(2), g(n, 3)) }
fn main() { let n = std::env::args().count() as i32 - 1; h(n); }
