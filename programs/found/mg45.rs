// A panic within the message of a panic: its own message is not made, and the program aborts.
use std::fmt;
struct A(u8);
impl fmt::Display for A { fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result { println!("in fmt {}", self.0); if self.0 > 0 { panic!("x {}", A(0)) } f.write_str("part") } }
struct D;
impl Drop for D { fn drop(&mut self) { println!("drop"); } }
fn main() { let _d = D; panic!("a {} b", A(1)); }
