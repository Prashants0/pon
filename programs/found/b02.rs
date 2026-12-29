// REFUSED, valid Rust: LowerExp / UpperExp as bounds and own impls: error[unsupported] Pon has no `std::fmt::LowerExp`.
// The message is clear, no wrong code. Display and Debug can be bounds and own impls already.
// See: pon check b02.pon
use std::fmt::{self, LowerExp};
struct P(f64);
impl LowerExp for P {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result { write!(f, "P{:e}", self.0) }
}
fn show<T: LowerExp>(x: T) { println!("{x:e}"); }
fn main() { show(P(2.5)); show(1500); }
