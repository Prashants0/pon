// WRONG PLACE of a panic, no macro in it: rustc says 5:19 (the call), Tovi 3:9.
fn main() {
    let c = std::cell::RefCell::new(1);
    let a = c.borrow();
    let mut b = c.borrow_mut();
    *b = 2; println!("{}", a);
}
