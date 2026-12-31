// Refusal of valid program (Piece 1, l03 neighbourhood): impl Display for &Local rejected even when Local does not implement Display.
// Commit 4d32bfa fixed overlap() in crates/tovi_front/src/block.rs:426-434, but the earlier check at crates/tovi_front/src/block.rs:242
// unconditionally reports conflicting-impls for any known trait (Display, Debug, Clone, PartialEq, ...) implemented on &T.
// How to see it:
//   rustc --edition=2024 n04.rs -o /tmp/n04_r && /tmp/n04_r   # prints "L(42)"
//   tovi25 build n04.rs -o /tmp/n04_p                         # fails: error[conflicting-impls]: `Display` is implemented for `&L` already
use std::fmt;
struct L(i32);
impl fmt::Display for &L {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result { write!(f, "L({})", self.0) }
}
fn main() {
    let l = L(42);
    println!("{}", &l);
}
