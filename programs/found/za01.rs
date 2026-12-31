// CRITICAL: Silent wrong result in --release (debug matches rustc).
// tovi_opt's mem.rs (`word: Some(ty == Ty::Usize)` at mem.rs:133, 327) assumes a Usize store cannot alias
// a non-Usize load (u64, f64, u8, etc.) and vice versa, miscompiling walk/hoist/carry when raw pointers
// alias across usize and u64/u8/f64 (or *mut T vs u64).
// Run: S/tmpq/at/cmp.sh TOVI za01.rs
fn pun_load(p: *mut u64, q: *mut usize) -> (u64, u64) {
    let a = unsafe { *p };
    unsafe { *q = 0x123456789abcdef0; }
    let b = unsafe { *p };
    (a, b)
}
fn pun_loop(p: *mut u64, q: *mut usize, n: usize) -> u64 {
    let mut sum = 0u64;
    for i in 0..n {
        unsafe { *q = i + 1; }
        sum += unsafe { *p };
    }
    sum
}
fn main() {
    let mut x: u64 = 1;
    let p: *mut u64 = &mut x;
    let q: *mut usize = p.cast();
    let (a, b) = pun_load(p, q);
    println!("{a} {b:x} {x:x}");
    let mut y: u64 = 0;
    let py: *mut u64 = &mut y;
    let qy: *mut usize = py.cast();
    println!("{} {}", pun_loop(py, qy, 5), y);
}
