use std::collections::LinkedList;
#[derive(Clone)]
struct D(i32);
impl Drop for D {
    fn drop(&mut self) { println!("{}", self.0); }
}
fn main() {
    let mut a = LinkedList::from([D(1), D(2)]);
    a.clone_from(&LinkedList::new());
}
