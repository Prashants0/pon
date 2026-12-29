// Both debug and release: rustc rejects E0502 for &mut x while &x is in use, Pon accepts.
fn main() { let mut x = 1; let _ = &x + *&mut x; }
