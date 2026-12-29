// Wrong accept E0282, unknown Rc target at the clone receiver. Changed hunt 52470896353.
use std::rc::Rc;
fn main() { let v = Rc::from("a"); let w: Rc<str> = v.clone(); }
