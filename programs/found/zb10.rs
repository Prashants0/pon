// zb10: path-qualified Box, Rc, and Weak after `as`.
fn main() {
    let b = Box::new([1i32, 2]) as std::boxed::Box<[i32]>;
    let r = std::rc::Rc::new([3i32, 4]) as std::rc::Rc<[i32]>;
    let w = std::rc::Rc::downgrade(&std::rc::Rc::new([5i32, 6])) as std::rc::Weak<[i32]>;
    println!("{b:?} {r:?} {}", w.upgrade().is_none());
}
