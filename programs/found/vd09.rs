const unsafe fn f() -> usize { 3 }
fn main() { let a = [0u8; unsafe { f() }]; println!("{}", a.len()); }
