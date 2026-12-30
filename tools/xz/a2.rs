// a panic inside a panic, caught inside a drop, catch_unwind, resume_unwind, payloads
use std::panic::*; use std::thread; use std::sync::*;
struct Quiet; impl Drop for Quiet { fn drop(&mut self) { let r = catch_unwind(|| { let v: Vec<i32> = vec![]; v[3] }); println!("in drop {} {}", r.is_err(), thread::panicking()); } }
struct Join(Option<thread::JoinHandle<i32>>); impl Drop for Join { fn drop(&mut self) { println!("join in drop {:?}", self.0.take().unwrap().join().map_err(|_| "err")); } }
fn text(e: Box<dyn std::any::Any + Send>) -> String { if let Some(s) = e.downcast_ref::<&'static str>() { format!("str {s}") } else if let Some(s) = e.downcast_ref::<String>() { format!("string {s}") } else if let Some(n) = e.downcast_ref::<i64>() { format!("i64 {n}") } else { "other".into() } }
fn main() {
    println!("{}", text(thread::spawn(|| { let _q = Quiet; let _r = Quiet; panic!("first") }).join().unwrap_err()));
    println!("{}", text(thread::spawn(|| { let _j = Join(Some(thread::spawn(|| if true { panic!("inner {}", 1) } else { 1 }))); let _k = Join(Some(thread::spawn(|| 7))); panic!("outer {}", 2) }).join().unwrap_err()));
    println!("{}", text(catch_unwind(|| { resume_unwind(Box::new(5i64)) }).unwrap_err()));
    println!("{}", text(catch_unwind(|| { std::panic::panic_any(6i64) }).unwrap_err()));
    println!("{}", text(thread::spawn(|| { std::panic::panic_any(String::from("own")) }).join().unwrap_err()));
    println!("{}", text(thread::spawn(|| { resume_unwind(thread::spawn(|| panic!("passed on")).join().unwrap_err()) }).join().unwrap_err()));
    for i in 0..4 { let r = catch_unwind(AssertUnwindSafe(|| { let r = catch_unwind(|| if i % 2 == 0 { panic!("a{i}") } else { i }); if i > 1 { panic!("b{i} {}", r.is_ok()) } r.is_ok() })); println!("{i} {:?} {}", r.map_err(text), thread::panicking()); }
    let r = catch_unwind(|| { let x: Option<u8> = None; x.unwrap() }); println!("{}", text(r.unwrap_err()));
    let r = catch_unwind(|| { let x: Result<u8, String> = Err("e".into()); x.unwrap() }); println!("{}", text(r.unwrap_err()));
    let r = catch_unwind(|| { assert_eq!(1 + 1, 3, "sum {}", 9) }); println!("{}", text(r.unwrap_err()));
    let r = catch_unwind(|| { unreachable!() }); println!("{}", text(r.map(|_: ()| ()).unwrap_err()));
    let r = catch_unwind(|| { let a = i32::MAX; let b = std::hint::black_box(1); a.checked_add(b).expect("too much") }); println!("{}", text(r.unwrap_err()));
    let m = Arc::new(Mutex::new(1)); let m2 = m.clone(); let r = catch_unwind(AssertUnwindSafe(move || { let mut g = m2.lock().unwrap(); *g = 2; panic!("x") })); println!("{} {} {}", r.is_err(), m.is_poisoned(), m.lock().unwrap_or_else(|e| e.into_inner()));
}
