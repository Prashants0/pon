// CRASH / WRONG VALUE / DROP MISSING, debug and --release, pon-threads2 02672141, no undefined behaviour. `ptr::read` empties what it reads: the original Box is null
// afterwards (SIGSEGV), an Rc too, `Some(Box)` becomes None, an enum another variant, and a type with its own Drop is never dropped. rustc: "5 Some(6)
// B7 dropped 7 dropped 8"; Pon: SIGSEGV at the first line; without it "None", "C" and no "dropped". The same for p.read(), NonNull::read, read_volatile,
// assume_init_read, and through *const of a `let` without mut. Right: String, Vec, numbers. Cause: special::READ in lower/known.rs hands the place over as moved.
use std::{mem, ptr};
struct D(i32); impl Drop for D { fn drop(&mut self) { println!("dropped {}", self.0) } }
enum E { B(D), C }
fn main() {
    let a = Box::new(5); mem::forget(unsafe { ptr::read(&a) }); println!("{a}");
    let o = Some(Box::new(6)); mem::forget(unsafe { ptr::read(&o) }); println!("{o:?}");
    let e = E::B(D(7)); mem::forget(unsafe { ptr::read(&e) }); match &e { E::B(d) => println!("B{}", d.0), E::C => println!("C") } drop(e);
    let d = D(8); mem::forget(unsafe { ptr::read(&d) });
}
