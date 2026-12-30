//! Arrays, tuples and structs are taken apart on some paths and moved as a whole on others, with panics. Made at random.
struct D(u32); impl Drop for D { fn drop(&mut self) { print!("{} ", self.0) } } struct S { a: D, s: String, b: D } fn d(n: &mut u32) -> D { *n += 1; D(*n) } fn eat<T>(_t: T) { print!("e ") } fn boom(n: &mut u32) { if *n % 3 == 0 { panic!("boom") } }
fn f0(k: u32, n: &mut u32) { let mut v: (D, [D; 4], [D; 3]) = (d(n), [d(n), d(n), d(n), d(n)], [d(n), d(n), d(n)]); if k == 0 { drop(v); boom(n); return; } if k > 1 { let (x0, [x1, x2, x3, _, ..], x4) = v; } else { let (x0, [.., _, x1, x2, _], x3) = v; eat(x0); } v = (d(n), [d(n), d(n), d(n), d(n)], [d(n), d(n), d(n)]); if k == 2 { if let (x0, _, x1) = v { } v = (d(n), [d(n), d(n), d(n), d(n)], [d(n), d(n), d(n)]); } print!("| "); }
fn f1(k: u32, n: &mut u32) { let mut v: [Box<D>; 4] = [Box::new(d(n)), Box::new(d(n)), Box::new(d(n)), Box::new(d(n))]; if k == 0 { eat(v); boom(n); return; } for i in 0..k { let [x0, x1, x2, ..] = v; v = [Box::new(d(n)), Box::new(d(n)), Box::new(d(n)), Box::new(d(n))]; } print!("| "); }
fn f2(k: u32, n: &mut u32) { let mut v: (Box<D>, [D; 3], D) = (Box::new(d(n)), [d(n), d(n), d(n)], d(n)); if k == 0 { eat(v); boom(n); return; } match v { (x0, x1, _) => { eat(x1); print!("m "); } } boom(n); v = (Box::new(d(n)), [d(n), d(n), d(n)], d(n)); print!("| "); }
fn f3(k: u32, n: &mut u32) { let mut v: [D; 4] = [d(n), d(n), d(n), d(n)]; if let [_, x0, _, _] = v { eat(x0); } boom(n); v = [d(n), d(n), d(n), d(n)]; print!("| "); let [x0, x1, _, x2] = v; eat(x0); eat(x1); }
fn f4(k: u32, n: &mut u32) { let mut v: [Box<D>; 2] = [Box::new(d(n)), Box::new(d(n))]; if k == 0 { drop(v); boom(n); return; } print!("| "); }
fn f5(k: u32, n: &mut u32) { let mut v: Box<S> = Box::new(S { a: d(n), s: String::from("s"), b: d(n) }); for i in 0..k { let S { b: x0, s: x1, .. } = *v; eat(x0); if i == 1 { return } v = Box::new(S { a: d(n), s: String::from("s"), b: d(n) }); } print!("| "); }
fn f6(k: u32, n: &mut u32) { let mut v: [S; 2] = [S { a: d(n), s: String::from("s"), b: d(n) }, S { a: d(n), s: String::from("s"), b: d(n) }]; if k == 0 { let [S { b: x0, .. }, x1] = v; v = [S { a: d(n), s: String::from("s"), b: d(n) }, S { a: d(n), s: String::from("s"), b: d(n) }]; } if let [S { a: x0, s: x1, .. }, S { b: x2, a: x3, .. }] = v { eat(x0); eat(x1); } v = [S { a: d(n), s: String::from("s"), b: d(n) }, S { a: d(n), s: String::from("s"), b: d(n) }]; print!("| "); match v { [.., S { a: x0, .. }] => { print!("m "); } } }
fn f7(k: u32, n: &mut u32) { let mut v: [D; 2] = [d(n), d(n)]; if k == 0 { eat(v); return; } print!("| "); }
fn f8(k: u32, n: &mut u32) { let mut v: [D; 2] = [d(n), d(n)]; if k > 0 { match v { [x0, x1] => { eat(x0); eat(x1); print!("m "); } } } else { let [_, x0 @ ..] = v; eat(x0); } v = [d(n), d(n)]; if k == 1 { eat(v); v = [d(n), d(n)]; } print!("| "); }
fn f9(k: u32, n: &mut u32) { let mut v: Box<Box<D>> = Box::new(Box::new(d(n))); if k == 0 { drop(v); return; } if k == 1 { drop(**v); return; } print!("| "); drop(**v); }
fn f10(k: u32, n: &mut u32) { let mut v: [D; 1] = [d(n)]; if k == 0 { let [x0] = v; boom(n); v = [d(n)]; } if k == 1 { let [.., _] = v; v = [d(n)]; } print!("| "); drop(v); }
fn f11(k: u32, n: &mut u32) { let mut v: [D; 4] = [d(n), d(n), d(n), d(n)]; if k == 0 { eat(v); v = [d(n), d(n), d(n), d(n)]; } print!("| "); }
fn f12(k: u32, n: &mut u32) { let mut v: S = S { a: d(n), s: String::from("s"), b: d(n) }; if k == 0 { eat(v); v = S { a: d(n), s: String::from("s"), b: d(n) }; } print!("| "); }
fn f13(k: u32, n: &mut u32) { let mut v: [[D; 4]; 1] = [[d(n), d(n), d(n), d(n)]]; if k == 0 { match v { [x0] => { print!("m "); } } v = [[d(n), d(n), d(n), d(n)]]; } print!("| "); }
fn main() {
for k in 0..4 { let mut n = 000; let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| f0(k, &mut n))); println!("/ 0 {k} {n} {}", r.is_ok()); }
for k in 0..4 { let mut n = 100; let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| f1(k, &mut n))); println!("/ 1 {k} {n} {}", r.is_ok()); }
for k in 0..4 { let mut n = 200; let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| f2(k, &mut n))); println!("/ 2 {k} {n} {}", r.is_ok()); }
for k in 0..4 { let mut n = 300; let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| f3(k, &mut n))); println!("/ 3 {k} {n} {}", r.is_ok()); }
for k in 0..4 { let mut n = 400; let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| f4(k, &mut n))); println!("/ 4 {k} {n} {}", r.is_ok()); }
for k in 0..4 { let mut n = 500; let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| f5(k, &mut n))); println!("/ 5 {k} {n} {}", r.is_ok()); }
for k in 0..4 { let mut n = 600; let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| f6(k, &mut n))); println!("/ 6 {k} {n} {}", r.is_ok()); }
for k in 0..4 { let mut n = 700; let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| f7(k, &mut n))); println!("/ 7 {k} {n} {}", r.is_ok()); }
for k in 0..4 { let mut n = 800; let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| f8(k, &mut n))); println!("/ 8 {k} {n} {}", r.is_ok()); }
for k in 0..4 { let mut n = 900; let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| f9(k, &mut n))); println!("/ 9 {k} {n} {}", r.is_ok()); }
for k in 0..4 { let mut n = 1000; let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| f10(k, &mut n))); println!("/ 10 {k} {n} {}", r.is_ok()); }
for k in 0..4 { let mut n = 1100; let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| f11(k, &mut n))); println!("/ 11 {k} {n} {}", r.is_ok()); }
for k in 0..4 { let mut n = 1200; let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| f12(k, &mut n))); println!("/ 12 {k} {n} {}", r.is_ok()); }
for k in 0..4 { let mut n = 1300; let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| f13(k, &mut n))); println!("/ 13 {k} {n} {}", r.is_ok()); } }
