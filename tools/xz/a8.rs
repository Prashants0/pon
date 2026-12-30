// poisoning
use std::sync::*; use std::thread; use std::time::Duration;
struct L<'a>(&'a Mutex<i32>); impl Drop for L<'_> { fn drop(&mut self) { match self.0.lock() { Ok(mut g) => { *g += 100; println!("drop ok") } Err(e) => { *e.into_inner() += 1000; println!("drop poisoned") } } } }
fn main() {
    let m = Arc::new(Mutex::new(5)); let c = m.clone();
    println!("{}", thread::spawn(move || { let mut g = c.lock().unwrap(); *g = 6; panic!("p") }).join().is_err());
    println!("{} {:?}", m.is_poisoned(), m); match m.lock() { Ok(_) => println!("?"), Err(e) => println!("{e} {e:?} {}", **e.get_ref()) }
    match m.try_lock() { Err(TryLockError::Poisoned(mut e)) => { **e.get_mut() += 1; println!("{}", e.into_inner()) } _ => println!("?") }
    match m.try_lock() { Err(e) => println!("{e} {e:?}"), _ => println!("?") };
    m.clear_poison(); println!("{:?} {:?}", m.is_poisoned(), m.lock());
    let g = m.lock().unwrap(); println!("{:?} {:?}", m, m.try_lock().map(|_| ()).map_err(|e| e.to_string())); drop(g);
    let c = m.clone(); println!("{}", thread::spawn(move || { let _l = L(&c); panic!("q") }).join().is_err()); println!("{:?}", m);
    let c = m.clone(); println!("{}", thread::spawn(move || { let _l = L(&c); let _g = c.try_lock(); drop(_g); let a = Mutex::new(1); let _x = a.lock().unwrap(); panic!("q") }).join().is_err()); println!("{:?}", m);
    let r = Arc::new(RwLock::new(String::from("s"))); let c = r.clone(); println!("{}", thread::spawn(move || { let _g = c.read().unwrap(); panic!("r") }).join().is_err()); println!("{:?} {}", r, r.is_poisoned());
    let c = r.clone(); println!("{}", thread::spawn(move || { let mut g = c.write().unwrap(); g.push('w'); panic!("r") }).join().is_err()); println!("{:?} {}", r, r.is_poisoned());
    { let x = r.read().is_err(); println!("{x}"); } { let x = r.try_write().is_err(); println!("{x}"); } { let x = r.write().map(|_| ()).map_err(|e| e.to_string()); println!("{x:?}"); }
    let v = Arc::try_unwrap(r).unwrap().into_inner(); println!("{:?}", v); println!("{:?}", v.unwrap_or_else(|e| e.into_inner()));
    let o = Arc::new(Once::new()); let c = o.clone(); println!("{}", thread::spawn(move || c.call_once(|| panic!("once"))).join().is_err()); println!("{:?} {}", o, o.is_completed());
    let c = o.clone(); println!("{:?}", thread::spawn(move || c.call_once(|| println!("never"))).join().unwrap_err().downcast_ref::<&str>());
    o.call_once_force(|s| println!("{} {:?}", s.is_poisoned(), s)); o.call_once(|| println!("never")); println!("{}", o.is_completed());
    static C: OnceLock<String> = OnceLock::new(); println!("{:?} {:?}", C, C.get()); println!("{}", thread::spawn(|| { C.get_or_init(|| panic!("i")); }).join().is_err()); println!("{:?} {:?} {:?} {:?}", C.set("a".into()), C.set("b".into()), C.get_or_init(|| "c".into()), C);
    static Z: LazyLock<i32> = LazyLock::new(zz); println!("{}", thread::spawn(|| { println!("{}", *Z); }).join().is_err()); println!("{:?}", thread::spawn(|| { println!("{}", *Z); }).join().unwrap_err().downcast_ref::<&str>());
    static Y: LazyLock<Mutex<Vec<i32>>> = LazyLock::new(yy); println!("{:?}", Y); let h: Vec<_> = (0..4).map(|i| thread::spawn(move || Y.lock().unwrap().push(i))).collect(); for x in h { x.join().unwrap() } let mut l = Y.lock().unwrap().clone(); l.sort(); println!("{l:?}");
    let p = Arc::new((Mutex::new(false), Condvar::new())); let c = p.clone(); let h = thread::spawn(move || { let g = c.0.lock().unwrap(); let r = c.1.wait_while(g, |x| !*x); r.is_err() }); thread::sleep(Duration::from_millis(50)); let c = p.clone(); let _ = thread::spawn(move || { let mut g = c.0.lock().unwrap(); *g = true; c.1.notify_all(); panic!("cv") }).join(); println!("{:?}", h.join().unwrap()); println!("{:?}", p.1.wait_timeout(p.0.lock().unwrap_or_else(|e| e.into_inner()), Duration::from_millis(5)).is_err());
    let mut m = Mutex::new(3); *m.get_mut().unwrap() += 1; println!("{:?} {:?} {:?}", m.into_inner(), Mutex::<u8>::default(), RwLock::from(4));
}
fn zz() -> i32 { panic!("lazy") }
fn yy() -> Mutex<Vec<i32>> { println!("init"); Mutex::new(vec![1]) }
