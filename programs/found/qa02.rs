// WRONG RESULT (silent). No hygiene in constants, statics, associated constants, enum values and array lengths.
// rustc prints "15 15 15 15 15 1005", Tovi "20 20 20 20 20 505".
// Place: consts.rs:67 builds its Parser without `origins` (lib.rs:747 sets them for functions only).
macro_rules! a { ($e:expr) => {{ let x = 10; $e + x }} }
macro_rules! i { ($i:ident) => {{ let x = 10; let $i = 5; x * 100 + $i }} }
const C: i32 = { let x = 5; a!(x) };
static T: i32 = { let x = 5; a!(x) };
struct S;
impl S { const K: i32 = { let x = 5; a!(x) }; }
#[derive(Clone, Copy)] enum E { A = { let x = 5; a!(x) } }
const J: i32 = i!(x);
fn main() {
    let v = [0u8; { let x = 5; a!(x) }];
    println!("{} {} {} {} {} {}", C, T, S::K, E::A as i32, v.len(), J);
}
