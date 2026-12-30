use std::sync::{Arc, Mutex, mpsc};
use std::thread;
fn main() {
    let value = Arc::new(Mutex::new(7));
    let v = value.clone();
    let (tx, rx) = mpsc::channel();
    let h = thread::spawn(move || {
        tx.send(3).unwrap();
        thread::park();
        let mut guard = v.lock().unwrap();
        *guard += 1;
        panic!("child");
    });
    let n = rx.recv().unwrap();
    h.thread().unpark();
    let err = h.join().unwrap_err();
    assert_eq!(err.downcast_ref::<&str>(), Some(&"child"));
    assert!(value.is_poisoned());
    println!("{} {}", n, *value.lock().unwrap_err().into_inner());
}
