// ve03: the type of the panic value differs from rustc: downcast_ref finds nothing or the wrong arm is taken.
// rustc: "str no" / "String gone". Pon 2886f5ee, debug and release: "String no" / "str gone".
use std::any::Any; struct D; impl Drop for D { fn drop(&mut self) {} }
fn kind(e: Box<dyn Any + Send>) -> String { if let Some(s) = e.downcast_ref::<&str>() { format!("str {s}") } else { format!("String {}", e.downcast_ref::<String>().unwrap()) } }
fn main() {
    let h = std::thread::spawn(|| { let _d = D; panic!("no") }); let r: std::thread::Result<()> = h.join(); println!("{}", kind(r.unwrap_err()));
    let h = std::thread::spawn(|| { let v: Option<i32> = "x".parse().ok(); v.expect("gone") }); println!("{}", kind(h.join().unwrap_err()));
}
