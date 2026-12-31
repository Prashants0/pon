// Both debug and release: rustc accepts contravariant HRTB fn pointer in trait impl, Tovi rejects error[wrong-signature] with self-contradictory message ("`fn(&str, &str) -> &str` here, but `fn(&str, &str) -> &str` in the trait"); tovi55 does it too.
trait Tr { fn f(&self, g: for<'a, 'b> fn(&'a str, &'b str) -> &'a str); }
struct S;
impl Tr for S { fn f(&self, _g: for<'a> fn(&'a str, &'a str) -> &'a str) {} }
fn main() {}
