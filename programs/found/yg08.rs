// Fault (Low): a panic in an own `Index::index` that is called through a function value gives a place in the library; Rust names
// a place in the program. Since 04dbb3ca (8c621ecf named line 12, where the function value is made). The repair is right for functions of
// the library (`Option::unwrap`), not for a function of the program behind a trait of the library.
// Place: crates/tovi_front/src/lower.rs:324, `closure`: `named` gives `Pos::LIBRARY` for every named function.
// How to see it: tovi run --no-daemon yg08.rs
// expected (rustc): panicked at yg08.rs:14:20: mine       got: panicked at library/tovi:1:0: mine
use std::ops::Index;
struct P(Vec<i32>);
impl Index<usize> for P { type Output = i32; fn index(&self, i: usize) -> &i32 { if i > 3 { panic!("mine") } &self.0[i] } }
fn main() {
    let p = P(vec![1]);
    let f = <P as Index<usize>>::index;
    println!("{}", f(&p, 0));
    println!("{}", f(&p, 9));
}
