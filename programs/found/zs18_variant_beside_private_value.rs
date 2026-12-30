mod a { const N: i32 = 12; pub use crate::b::*; } mod b { pub enum Q { N(i32) } pub use self::Q::N; } use a::N; fn main() { let _ = N(1); println!("14"); }
