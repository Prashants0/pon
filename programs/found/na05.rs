// Wrong accept, rustc lifetime may not live long enough (no number), associated constant with placeholder lifetime (changed, hunt 52465192449).
#[derive(Clone, Copy, PartialEq)] struct C<'a> { n: &'a str, v: u8 }
impl<'a> C<'a> { const BLUE: C<'_> = Self { n: "blue", v: 2 }; }
fn main() {}
