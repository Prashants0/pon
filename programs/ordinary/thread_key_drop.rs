use std::cell::Cell;
struct Mark(i32);
impl Drop for Mark {
    fn drop(&mut self) {
        println!("{}", self.0);
    }
}
thread_local! {static KEY: Cell<Mark> = const { Cell::new(Mark(1)) };}
fn main() {
    KEY.set(Mark(2));
}
