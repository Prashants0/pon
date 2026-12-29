// Wrong accept E0658: an attribute (here a doc comment) before the expression `_ = ..`. From fuzz on GitHub, hunt 52472128880.
fn main() {
    /// a
    _ = 1 + 5
}
