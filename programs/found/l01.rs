use std::cell::RefCell;
fn main() {
    let v = RefCell::new(vec![1, 2, 3]);
    let i = 1.0f64;
    let mut l = v.borrow_mut();
    match l.get_mut(i as usize) {
        Some(slot) if i >= 0.0 => *slot = 7,
        _ => {}
    }
    drop(l);
    println!("{:?}", v.borrow().get(i as usize));
}
