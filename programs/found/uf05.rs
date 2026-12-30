// A store that a later one covers stays if a panic between them lets a drop see it.
struct L { b: i64, c: i64 } impl Drop for L { fn drop(&mut self) { println!("l{} {}", self.b, self.c); } }
fn arg() -> i32 { std::env::args().count() as i32 - 1 }
#[inline(never)] fn f(a: &[i32], i: usize, v: &mut L) -> i32 { v.b = 1; let x = a[i]; v.b = 2; x }
fn main() { let mut l = L { b: 7, c: 0 }; f(&[1, 2], 2 + arg() as usize, &mut l); }
