// thread_local destructors, order and panics; exit of main while threads run; names; ids
use std::cell::*; use std::thread; use std::sync::*; use std::time::Duration;
struct L(&'static str); impl Drop for L { fn drop(&mut self) { println!("drop {} {:?}", self.0, thread::current().name()); } }
thread_local! { static A: L = L("a"); static B: RefCell<Vec<L>> = RefCell::new(vec![]); static C: Cell<i32> = const { Cell::new(4) }; }
fn main() {
    thread::Builder::new().name("t1".into()).spawn(|| { A.with(|a| println!("{}", a.0)); B.with_borrow_mut(|b| { b.push(L("b1")); b.push(L("b2")); }); C.set(C.get() + 1); println!("{}", C.get()); }).unwrap().join().unwrap();
    println!("{}", C.get());
    let r = thread::Builder::new().name("t2".into()).spawn(|| { A.with(|_| ()); let _k = L("local"); panic!("t2") }).unwrap().join(); println!("{}", r.map(|_: ()| ()).is_err());
    let (a, b) = (thread::current().id(), thread::spawn(|| thread::current().id()).join().unwrap()); println!("{} {}", a == b, a == thread::current().id());
    let p = Arc::new((Mutex::new(false), Condvar::new())); let q = p.clone(); let h = thread::spawn(move || { let mut g = q.0.lock().unwrap(); while !*g { g = q.1.wait(g).unwrap(); } 5 }); *p.0.lock().unwrap() = true; p.1.notify_all(); println!("{}", h.join().unwrap());
    thread::spawn(|| { let _l = L("never"); thread::sleep(Duration::from_secs(30)); });
    thread::sleep(Duration::from_millis(20)); println!("end");
}
