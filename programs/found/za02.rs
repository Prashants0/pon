// HIGH: Wrong accept + use-after-free.
// *mut T, UnsafeCell<T>, and AtomicPtr<T> are treated as covariant in T instead of invariant
// (crates/tovi_front/src/flow/regions.rs:326 only lists "Cell" | "RefCell").
// rustc --edition 2024 refuses all three lifetime shrink functions; Tovi accepts and reads freed memory.
// Run: S/tmpq/at/cmp.sh TOVI za02.rs
use std::cell::UnsafeCell;
use std::sync::atomic::AtomicPtr;
use std::ptr::null_mut;

fn shrink_mut<'a>(p: *mut &'static str) -> *mut &'a str { p }
fn shrink_cell<'a, 'b>(c: &'b UnsafeCell<&'static str>) -> &'b UnsafeCell<&'a str> { c }
fn shrink_atomic<'a, 'b>(a: &'b AtomicPtr<&'static str>) -> &'b AtomicPtr<&'a str> { a }

fn main() {
    let mut r: &'static str = "hello";
    {
        let s = String::from("boom");
        let p: *mut &str = shrink_mut(&mut r);
        unsafe { *p = s.as_str(); }
    }
    let c: UnsafeCell<&'static str> = UnsafeCell::new("hello");
    {
        let s = String::from("boom");
        let c2: &UnsafeCell<&str> = shrink_cell(&c);
        unsafe { *c2.get() = s.as_str(); }
    }
    let a: AtomicPtr<&'static str> = AtomicPtr::new(null_mut());
    let _a2: &AtomicPtr<&str> = shrink_atomic(&a);
    println!("{} {}", r.len(), unsafe { (*c.get()).len() });
}
