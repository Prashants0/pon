// Fault (Low, valid Rust refused, NEW with 48bf5cc9: pon67 accepted it): the repair of zb04 counts variants that can have no value.
// Place: crates/pon_front/src/check/choice.rs is_variable: `variants_of(s).len() > 1`; the message of the coverage check would be the right one to ask.
// rustc: "only".  Pon: error[refutable-pattern]: `V` does not cover every variant of `E`
use std::convert::Infallible;
enum E { V, W(Infallible) }
use E::V;
fn main() { let V = V; println!("only"); }
