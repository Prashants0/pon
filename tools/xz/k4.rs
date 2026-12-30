use std::sync::*; use std::panic::*; use std::thread;
struct D(i32); impl Drop for D { fn drop(&mut self) { println!("d{}", self.0) } }
struct E(D); impl std::fmt::Debug for E { fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result { f.write_str("E") } }
fn main() {
    let r: Result<i32, E> = Err(E(D(1)));
    println!("{}", catch_unwind(AssertUnwindSafe(|| r.unwrap())).is_err());
    let r: Result<i32, E> = Err(E(D(2)));
    println!("{}", catch_unwind(AssertUnwindSafe(|| r.expect("x"))).is_err());
    let m = Mutex::new(1); let l = RwLock::new(1);
    let _ = catch_unwind(|| { let _g = m.lock().unwrap(); let _h = l.write().unwrap(); panic!("p") });
    println!("{}", catch_unwind(|| *m.lock().unwrap() += 1).is_err());
    println!("m free {}", !matches!(m.try_lock(), Err(TryLockError::WouldBlock)));
    println!("{}", catch_unwind(|| *l.write().unwrap() += 1).is_err());
    println!("l free {}", !matches!(l.try_write(), Err(TryLockError::WouldBlock)));
    println!("{}", catch_unwind(|| *l.read().unwrap() + 1).is_err());
    println!("l free {}", !matches!(l.try_write(), Err(TryLockError::WouldBlock)));
    thread::scope(|s| { let h = s.spawn(|| { let mut g = l.write().unwrap(); *g += 1; }); println!("{}", h.join().is_err()); });
    println!("l free {}", !matches!(l.try_write(), Err(TryLockError::WouldBlock)));
}
