// A value that is complete goes away too if a temporary value of the same statement panics.
struct D(i32); impl Drop for D { fn drop(&mut self) { println!("d{}", self.0); if self.0 == 2 { panic!("in drop") } } }
fn look(d: &D) -> i32 { d.0 + 5 }
fn main() { let _z = [D(1), D(look(&D(2)))]; println!("end"); }
