// Fault (Medium): a panic directly inside the user's own `impl Index`/`IndexMut` names a line inside `index`; Rust names
// the place of `grid[(9, 0)]`. `Index::index` and `IndexMut::index_mut` are #[track_caller] in the standard library, and
// every implementation inherits that. It holds for bounds checks, overflow, unwrap/expect, panic! and assert! written in
// `index` itself, not for the functions which `index` calls. Ordinary for matrix and grid types. Older than 15532cb0.
// Place: crates/tovi_front/src/lower.rs, `tracks`: only names of library functions, not the implementations of the user.
// How to see it: tovi run --no-daemon yd01.rs   (the same with --release)
// expected (rustc): yd01.rs:19:24: index out of bounds: the len is 4 but the index is 18
// got: yd01.rs:14:16 (inside `index`)
use std::ops::Index;
struct Grid(Vec<i32>, usize);
impl Index<(usize, usize)> for Grid {
    type Output = i32;
    fn index(&self, p: (usize, usize)) -> &i32 {
        &self.0[p.0 * self.1 + p.1]
    }
}
fn main() {
    let grid = Grid(vec![1, 2, 3, 4], 2);
    println!("{}", grid[(9, 0)]);
}
