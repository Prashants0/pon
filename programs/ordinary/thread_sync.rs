use std::sync::{Arc, Condvar, Mutex, Barrier, Once, OnceLock, LazyLock, RwLock};
use std::thread;
use std::time::Duration;
fn main() {
    let pair = Arc::new((Mutex::new(false), Condvar::new()));
    let child = pair.clone();
    let b = Arc::new(Barrier::new(2));
    let c = b.clone();
    let h = thread::Builder::new().name("worker".to_string()).stack_size(262144).spawn(move || {
        assert_eq!(thread::current().name(), Some("worker"));
        let (lock, cv) = &*child;
        *lock.lock().unwrap() = true;
        cv.notify_one();
        c.wait().is_leader()
    }).unwrap();
    let (lock, cv) = &*pair;
    let g = cv.wait_while(lock.lock().unwrap(), |v| !*v).unwrap();
    let (g, timed) = cv.wait_timeout(g, Duration::from_millis(1)).unwrap();
    assert!(timed.timed_out());
    drop(g);
    assert_ne!(b.wait().is_leader(), h.join().unwrap());
    let l = RwLock::new(4);
    println!("{:?}", l);
    let r = l.read().unwrap();
    println!("{} {:?}", *r, l.try_write());
    drop(r);
    *l.write().unwrap() += 1;
    let o = Once::new();
    o.call_once(|| println!("once"));
    o.call_once(|| panic!("again"));
    let cell = OnceLock::new();
    println!("{:?}", cell.get_or_init(|| 16));
    let lazy = LazyLock::new(|| 31);
    println!("{:?} {} {}", lazy, *lazy, *l.read().unwrap());
    thread::park_timeout(Duration::from_millis(1));
    assert!(thread::available_parallelism().unwrap().get() > 0);
}
