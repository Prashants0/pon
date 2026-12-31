// Behavior, both modes, flat_map try_fold to completion. rustc 01ddSome(2), Tovi 0d1dSome(2).
struct A(bool);
impl Iterator for A { type Item=i32; fn next(&mut self)->Option<i32> { if self.0 { None } else { self.0=true; Some(1) } } }
impl Drop for A { fn drop(&mut self) { print!("d") } }
fn main(){ let mut it=(0..2).flat_map(|i|{print!("{i}"); A(false)}); let n=it.try_fold(0,|s,x|Some(s+x));println!("{n:?}"); }
