use std::sync::*;
use std::sync::atomic::*;
use std::panic::*;
use std::thread;
static LIVE: AtomicI64 = AtomicI64::new(0);
struct D(Vec<u64>);
impl D { fn new(n: u64) -> D { LIVE.fetch_add(1, Ordering::Relaxed); D(vec![n; 5]) } }
impl Drop for D { fn drop(&mut self) { assert!(self.0.iter().all(|x| *x == self.0[0])); LIVE.fetch_sub(1, Ordering::Relaxed); } }
#[inline(never)] fn deep(n: u64, a: f64, d: &D) -> f64 { let x = D::new(n); if n == 0 { if a > 1.0 { panic!("bottom {}", d.0[0]) } let v: Vec<u8> = Vec::new(); return v[d.0.len()] as f64 } let r = deep(n - 1, a * 1.5, &x) + a; r + x.0[1] as f64 }
fn main() {
    set_hook(Box::new(|_| {}));
    let m = Arc::new(Mutex::new(0u64)); let bad = Arc::new(AtomicU64::new(0));
    let hs: Vec<_> = (0..8u64).map(|k| { let (m, bad) = (m.clone(), bad.clone()); thread::spawn(move || {
        let mut sum = 0u64; let mut f = 0.5f64;
        for i in 0..400u64 {
            let keep = D::new(i); let a = i * 3 + k; let b = a ^ 77; let c = f * 1.01;
            let r = catch_unwind(AssertUnwindSafe(|| { let e = D::new(i + 1); let mut g = m.lock().unwrap_or_else(|e| e.into_inner()); *g += 1; if i % 2 == 0 { drop(g); deep(i % 13, 1.0 / (i % 3 + 1) as f64, &e) } else { deep(i % 7, 0.9, &e) } }));
            let text = match r { Ok(_) => "fine".to_string(), Err(e) => match e.downcast::<String>() { Ok(s) => *s, Err(e) => match e.downcast_ref::<&str>() { Some(s) => s.to_string(), None => "?".into() } } };
            sum = sum.wrapping_mul(31).wrapping_add(text.len() as u64 + a + b + keep.0[2]); f = c; if text.starts_with("index") { bad.fetch_add(1, Ordering::Relaxed); }
        }
        if k % 2 == 1 { let _x = D::new(1); panic_any(sum) } (sum, f)
    }) }).collect();
    for h in hs { match h.join() { Ok((s, f)) => println!("ok {s} {f:.6}"), Err(e) => println!("err {:?}", e.downcast_ref::<u64>()) } }
    println!("{} {} {} {}", LIVE.load(Ordering::Relaxed), m.is_poisoned(), bad.load(Ordering::Relaxed), *m.lock().unwrap_or_else(|e| e.into_inner()));
}
