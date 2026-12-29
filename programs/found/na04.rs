// Wrong accept E0658, operator on reference in associated const (changed, hunt 52465192449).
trait Tr { const X: i32 = 1; }
impl<T: Tr> Tr for Option<T> { const X: i32 = &T::X + 1; }
fn main() {}
