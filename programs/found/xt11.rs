// serious: accepted, rustc refuses | crates/tovi_front/src/check/call.rs:695 (discriminant)
// xs07 looks at the type only once, when the call is met. If it is still open and becomes an integer later, nothing looks again. Repair: put the call on the list of what is looked at when the types are known.
// rustc: refused: error: the return value of `mem::discriminant` is unspecified when called with a non-enum type
// Tovi 135b11480: true 0
fn main() { let x = Default::default(); let d = std::mem::discriminant(&x); let y: u8 = x; println!("{:?} {y}", d == d); }
