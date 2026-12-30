use std::panic::catch_unwind; use std::thread; use std::sync::{Mutex, mpsc};
struct P; impl Drop for P { fn drop(&mut self) { let _ = catch_unwind(|| panic!("in drop")); } }
fn main() {}
#[test] fn ok_caught() { assert!(catch_unwind(|| panic!("z")).is_err()); }
#[test] fn ok_joined() { assert!(thread::spawn(|| panic!("z")).join().is_err()); }
#[test] fn ok_many() { for i in 0..300 { let _ = catch_unwind(|| if i % 2 == 0 { panic!("n {i}") } else { [1][i] }); } }
#[test] #[should_panic(expected = "boom")] fn ok_should() { let _ = thread::spawn(|| panic!("in")).join(); panic!("boom"); }
#[test] #[should_panic(expected = "index is 7")] fn ok_should2() { let _ = catch_unwind(|| panic!("in")); let v = vec![1]; let _ = v[std::hint::black_box(7)]; }
#[test] #[should_panic(expected = "PoisonError")] fn ok_poison() { let m = Mutex::new(1); let _ = catch_unwind(|| { let _g = m.lock().unwrap(); panic!() }); let _ = m.lock().unwrap(); }
#[test] fn ok_chan() { let (t, r) = mpsc::channel(); let h = thread::spawn(move || { t.send(1).unwrap(); panic!("late") }); assert_eq!(r.iter().sum::<i32>(), 1); assert!(h.join().map(|_: ()| ()).is_err()); }
#[test] #[should_panic] fn bad_should() { let _ = catch_unwind(|| panic!("z")); }
#[test] #[should_panic(expected = "in")] fn bad_should2() { let _ = catch_unwind(|| panic!("in")); panic!("other"); }
#[test] fn bad_plain() { let _ = catch_unwind(|| panic!("in")); assert_eq!(1, 2); }
#[test] fn bad_join() { thread::spawn(|| panic!("inner")).join().unwrap(); }
#[test] fn bad_scope() { thread::scope(|s| { s.spawn(|| panic!("sc")); }); }
