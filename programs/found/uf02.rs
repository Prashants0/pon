// The other elements go away before a second panic aborts.
struct D(i32); impl Drop for D { fn drop(&mut self) { println!("d{}", self.0); if self.0 == 1 { panic!("in drop") } } }
fn main() { let _v = vec![D(1), D(2)]; let n = std::env::args().count(); println!("{}", [1, 2][n + 1]); }
