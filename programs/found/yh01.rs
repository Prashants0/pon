// A constant whose value is made by a function that takes a reference to a type which needs that constant for its own size.
#[derive(Clone, Copy)] struct Leaf { of: Option<&'static Wide>, b: bool }
#[derive(Clone, Copy)] enum Wide { X([Option<Leaf>; FOUR]), Z }
const fn leaf(x: &Leaf) -> usize { 3 + x.b as usize }
const FOUR: usize = leaf(&Leaf { of: None, b: true });
fn main() { let w = Wide::X([Some(Leaf { of: Some(&Wide::Z), b: true }); FOUR]); if let Wide::X(a) = w { println!("{}", a.len()) } }
