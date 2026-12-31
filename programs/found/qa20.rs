// WRONG TEXT in a panic: the parentheses rustc shows around an argument are missing, so the message shows another expression.
// rustc: "assertion failed: (a + 0) as u8 == 0", Tovi: "assertion failed: a + 0 as u8 == 0". Also !(a + 0).eq(&1), -(a + 0) == 1.
// And a call in the condition is shown expanded: assert!(a == id!(0)) gives "a == 0" for "a == id!(0)".
macro_rules! ck { ($e:expr) => { assert!($e as u8 == 0) } }
fn main() { let a = std::env::args().count() as i32; ck!(a + 0); }
