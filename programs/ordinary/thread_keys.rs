use std::cell::{Cell, RefCell};
thread_local! {
    #[allow(dead_code)]
    pub(crate) static C: Cell<i32> = const { let n = 3; Cell::new(n+1) };
    pub static R: RefCell<Vec<i32>> = const { RefCell::new(Vec::new()) };
    #[cfg(any())] static NOPE: Missing = wrong();
    static D: Mark = Mark;
    static E: Cell<i32> = Cell::new(2)
}
struct Mark;
impl Drop for Mark {
    fn drop(&mut self) {
        println!("{:?} {}", D.try_with(|_| 1), E.get());
    }
}
fn main() {
    println!("{}", C.get());
    D.with(|_| ());
    R.with_borrow_mut(|v| v.push(1));
    println!("{:?}", R.take());
}
