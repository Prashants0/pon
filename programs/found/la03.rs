// Valid: rustc prints ok. Tovi said `bad-cast`; it is `unsupported`.
#[allow(dead_code)] struct S(i32); #[allow(dead_code)] enum E { X } #[allow(dead_code)] fn g(x: i32) -> i32 { x } type T = (i32, i32);
fn main() { let _x = (1, 2) as T; println!("ok") }
