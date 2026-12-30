use std::any::Any; use std::cell::RefCell; use std::collections::HashMap;
fn kind(e: &Box<dyn Any + Send>) -> String { if let Some(s) = e.downcast_ref::<&str>() { format!("str {s:?}") } else if let Some(s) = e.downcast_ref::<String>() { format!("String {s:?}") } else { "other".into() } }
fn t(n: &str, f: impl FnOnce() + Send + 'static) { let e = std::thread::spawn(f).join().unwrap_err(); println!("{n}: {}", kind(&e)); }
fn z() -> usize { std::env::args().count() - 1 }
fn main() {
 t("lit", || panic!("lit")); t("fmt", || panic!("a {}", z())); t("fmtlit", || panic!("a {}", "b")); t("fmtnum", || panic!("a {}", 1)); t("braces", || panic!("a {{}}")); t("empty", || panic!());
 t("none", || { None::<i32>.unwrap(); }); t("expect", || { None::<i32>.expect("ex"); }); t("err", || { Err::<i32, i32>(3).unwrap(); }); t("errex", || { Err::<i32, i32>(3).expect("q"); }); t("uerr", || { Ok::<i32, i32>(3).unwrap_err(); });
 t("oob", || { let v = vec![1]; let _ = v[z() + 5]; }); t("div", || { let _ = 1 / z(); }); t("rem", || { let _ = 1 % z(); }); t("add", || { let _ = usize::MAX - z() + 1 + z(); }); t("sub", || { let _ = z() - 1; }); t("neg", || { let _ = -(i32::MIN + z() as i32); }); t("shl", || { let _ = 1u32 << (z() + 32); });
 t("assert", || assert!(z() == 1)); t("assertlit", || assert!(z() == 1, "m")); t("assertfmt", || assert!(z() == 1, "m {}", z())); t("asserteq", || assert_eq!(z(), 1)); t("asserteqm", || assert_eq!(z(), 1, "why"));
 t("unreach", || unreachable!()); t("unreachlit", || unreachable!("q")); t("unreachf", || unreachable!("q {}", z())); t("todo", || todo!()); t("todolit", || todo!("x")); t("unimpl", || unimplemented!()); t("unimpll", || unimplemented!("x"));
 t("cell", || { let c = RefCell::new(1); let _a = c.borrow_mut(); let _b = c.borrow_mut(); }); t("slice", || { let v = vec![1]; let _ = &v[z() + 2..]; }); t("slice2", || { let v = vec![1]; let _ = &v[z() + 1..z()]; }); t("str", || { let _ = &"é"[z() + 1..]; }); t("remove", || { vec![1].remove(z() + 3); }); t("map", || { let m: HashMap<i32, i32> = HashMap::new(); let _ = m[&1]; });
  t("copy", || { let mut a = [1, 2]; a.copy_from_slice(&[1][..z() + 1]); }); t("swaprem", || { vec![1].swap_remove(z() + 3); });  t("chunks", || { let _ = [1].chunks(z()); }); t("parse", || { "x".parse::<i32>().unwrap(); }); t("stepby", || { let _ = (0..3).step_by(z()); });
 let e = std::thread::spawn(|| panic!("x")).join(); println!("{e:?}"); println!("{}", std::thread::panicking());
}
