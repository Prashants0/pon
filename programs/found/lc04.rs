// Behavior, both modes, sorting zero-sized values with Drop. rustc prints nothing, Tovi prints kk.
struct Z;
impl Drop for Z { fn drop(&mut self) {} }
fn main() { let mut v = vec![Z,Z]; v.sort_by_key(|_| { print!("k"); 1 }); }
