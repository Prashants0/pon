// zb06: Rc::get_mut on Rc<str> produces unsupported &mut str (must report unsupported, not ICE).
use std::rc::Rc;

fn main() {
    let mut r: Rc<str> = Rc::from("hello");
    println!("{:?}", Rc::get_mut(&mut r));
    println!("{:?}", Rc::get_mut(&mut r).map(|s| s.len()));
}
