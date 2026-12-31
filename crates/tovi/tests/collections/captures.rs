// A closure that keeps so much that its parts and the arguments do not fit into registers is handed over by its address.
struct D(i32);
impl Drop for D { fn drop(&mut self) { print!("~{} ", self.0); } }
fn by<C, R, F: Fn(C, i64) -> R>(f: F, a: C, b: C) -> (R, R) { (f(a, 1), f(b, 2)) }
fn by_mut<C, R, F: FnMut(C, i64) -> R>(mut f: F, a: C, b: C) -> (R, R) { let x = f(a, 1); (x, f(b, 2)) }
fn by_dyn<C, R>(f: &mut dyn FnMut(C, i64) -> R, a: C, b: C) -> (R, R) { let x = f(a, 1); (x, f(b, 2)) }
fn main() {
    let (mut a, mut b, mut c, mut d, mut e, mut g) = (1, 2, 3, 4, 5, 6);
    let new = |n| Some(D(n));
    let f = |x: Option<D>, n: i64| Some((x, a + b + c + n));
    let r = by(f, new(1), None); println!("{:?}", r.0.map(|r| (r.0.is_some(), r.1)));
    let f = |x: Option<D>, n: i64| Some((x, a + b + c + d + n));
    let r = by(f, new(2), None); println!("{:?}", r.0.map(|r| (r.0.is_some(), r.1)));
    let r = (f(new(3), 5), f(None, 6)); println!("{:?}", r.1.map(|r| (r.0.is_some(), r.1)));
    let f = |x: Option<D>, n: i64| Some((x, a + b + c + d + e + g + n));
    let r = by(&f, new(4), new(5)); println!("{:?}", r.1.map(|r| (r.0.is_some(), r.1)));
    let mut f = |x: Option<D>, n: i64| { a += n; b += a; c += b; d += c; Some(x) };
    let r = f(new(6), 1); let r = f(r.unwrap(), 2); println!("{}", r.is_some());
    let r = by_mut(|x: (i64, D), n| { a += n; b += a; c += b; d += c; e += d; (x.0 + e, x.1) }, (1, D(7)), (2, D(8))); println!("{} {}", r.0.0, r.1.0);
    let r = by_dyn(&mut |x: (i64, D), n| { a += n; b += a; c += b; d += c; e += d; g += e; (x.0 + g, x.1) }, (1, D(7)), (2, D(8))); println!("{} {}", r.0.0, r.1.0);
    let r = by_mut(|x: String, n| { a += n; b += a; c += b; d += c; e += d; Some(x + "!") }, String::from("s"), String::from("t")); println!("{r:?}");
    let r = by(move |x: [f64; 3], n| (x[0] + (a + b + c + d + e + g + n) as f64, x), [0.5; 3], [1.5; 3]); println!("{r:?}");
    println!("{a} {b} {c} {d} {e} {g}");
}
