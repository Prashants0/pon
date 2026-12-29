// Wrong accept E0277, unsuffixed integer defaults to i32 when casting Box to dyn T. Changed hunt 52467170238.
trait T {}
impl T for u8 {}
fn main() { let b = Box::new(1) as Box<dyn T>; }
