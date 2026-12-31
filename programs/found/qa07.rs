// ACCEPTED, rustc refuses (E0425): the free x of a macro that another macro defines takes the caller's x. Tovi prints "100".
// Same cause as qa01. In a constant (cause of qa02) also without the second macro: const J: i32 = { let x = 5; free!() };
macro_rules! b { ($v:expr) => {{ macro_rules! g { () => { x + $v } } g!() }} }
fn main() { let x = 50; println!("{}", b!(x)); }
