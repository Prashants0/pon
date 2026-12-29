// Behavior both modes, ZST with Drop. reserve and reserve_exact should accept usize::MAX on an empty vector.
struct Z;
impl Drop for Z { fn drop(&mut self) {} }
fn main() { let mut v:Vec<Z>=Vec::new(); v.reserve(usize::MAX); v.reserve_exact(usize::MAX); println!("{}",v.len()); }
