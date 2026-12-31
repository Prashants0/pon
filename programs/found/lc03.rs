// Behavior, both modes, zero-sized element with Drop. rustc prints 0, Tovi panics capacity overflow.
struct Z;
impl Drop for Z {fn drop(&mut self) {print!("d");}}
fn main(){let v:Vec<Z>=Vec::with_capacity(usize::MAX); println!("{}",v.len());}
