// WRONG ACCEPT: the statement `v;` moves a `&mut` (rustc E0382); found by the search on GitHub.
fn put(v: &mut [i32]) { v[1] = 5; v; v[2] = 6; }
fn main() { let mut a = [1, 2, 3]; put(&mut a); println!("{a:?}"); }
