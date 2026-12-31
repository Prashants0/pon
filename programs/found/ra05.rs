// HIGH (wrong accept): Associated type lifetime bounds (`type Out: 'static;` / `type Out: 'a;`) are not checked
// on trait impls (unlike `where Self::Out: 'static` on the trait).
// rustc --edition 2024 refuses (E0477). tovi36 accepts.
trait Tr { type Out: 'static; }
struct S<'a>(&'a str);
impl<'a> Tr for S<'a> { type Out = &'a str; }
fn main() {}
