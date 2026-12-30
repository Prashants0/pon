// A key of thread_local! as a value of the type LocalKey: in a struct, as an argument, in another thread.
use std::cell::{Cell, RefCell}; use std::thread::{self, LocalKey};
thread_local! { static A: RefCell<Vec<u32>> = RefCell::new(vec![1]); static B: RefCell<Vec<u32>> = const { RefCell::new(Vec::new()) }; static N: Cell<usize> = const { Cell::new(3) }; static S: String = "s".repeat(3) }
struct Pool { of: &'static LocalKey<RefCell<Vec<u32>>>, n: usize }
impl Pool { fn put(&self, x: u32) { self.of.with_borrow_mut(|v| v.push(x)) } fn all(&self) -> Vec<u32> { self.of.take() } }
fn add<T: Clone + 'static>(k: &'static LocalKey<RefCell<Vec<T>>>, t: T) -> usize { k.with(|v| { v.borrow_mut().push(t.clone()); v.borrow().len() }) }
fn text(k: &'static LocalKey<String>) -> usize { k.with(String::len) }
fn main() {
    let ps = [Pool { of: &A, n: 1 }, Pool { of: &B, n: 2 }];
    for p in &ps { p.put(7); p.put(8); println!("{} {:?} {:?}", p.n, p.all(), p.all()); }
    println!("{} {}", add(&A, 5), add(&A, 6));
    let k: &'static LocalKey<_> = &N; k.set(9);
    thread::spawn(move || { println!("{} {}", k.get(), text(&S)); k.set(1); println!("{:?}", A.replace(vec![])) }).join().unwrap();
    println!("{}", N.get());
}
