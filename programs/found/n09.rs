// WRONG ACCEPT: the same constant twice in one block, in the same words, and one of that name outside (rustc E0428); found by the search on GitHub.
const N: i32 = 5;
fn a() -> i32 {
 const N: i32 = 5; const N: i32 = 5;
 N }
fn main() { println!("{} {}", a(), N); }
