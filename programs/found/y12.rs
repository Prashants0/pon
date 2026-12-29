// rustc --edition=2024 (debug and -O): prints `ok`.
// Pon (debug and --release): exit 1, `error[not-in-trait]: the trait \`Hash\` has no function \`hash_slice\`; put it in an \`impl\` block of its own, without a trait`.
// Place: crates/pon_front/src/std.pon (`Hash` omits `hash_slice`), so block.rs:163 fires `not-in-trait` before block.rs:171 (`"Hash"` unsupported branch).
use std::hash::{Hash, Hasher};
struct S(i32);
impl Hash for S {
    fn hash<H: Hasher>(&self, state: &mut H) { self.0.hash(state); }
    fn hash_slice<H: Hasher>(data: &[Self], state: &mut H) { for x in data { x.0.hash(state); } }
}
fn main() { let _ = S(1); println!("ok"); }
