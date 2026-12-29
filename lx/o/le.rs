struct D(i32); impl Drop for D { fn drop(&mut self) { print!("{} ", self.0); } }
fn o(k: i32) -> [Option<D>; 3] { [Some(D(1)), if k == 0 { None } else { Some(D(2)) }, Some(D(3))] }
fn a(k: i32) { let v = o(k); let [Some(x), Some(y), _] = v else { return }; print!("{} {} ", x.0, y.0); }
fn b(k: i32) { let v = o(k); let [Some(x), Some(y), _] = v else { print!("else "); return }; print!("{} {} ", x.0, y.0); }
fn c(k: i32) { let v = o(k); if let [Some(x), Some(y), _] = v { print!("{} {} ", x.0, y.0); return; } print!("else "); }
fn d(k: i32) { let v = o(k); if let [Some(x), Some(y), _] = v { print!("{} {} ", x.0, y.0); } else { print!("else "); } }
fn e(k: i32) { let v = o(k); match v { [Some(x), Some(y), _] => print!("{} {} ", x.0, y.0), _ => { print!("else "); return } } print!("e "); }
fn f(k: i32) { let v = o(k); let [_, Some(y), _] = v else { return }; print!("{} ", y.0); }
fn g(k: i32) { for _ in 0..1 { let v = o(k); let [_, Some(y), _] = v else { continue }; print!("{} ", y.0); } }
fn h(v: [Option<D>; 3]) { let [_, Some(y), _] = v else { return }; print!("{} ", y.0); }
fn i(k: i32) { let v = o(k); let [_, Some(y), _] = v else { return }; print!("{} ", y.0); drop(y); let w = o(1); print!("w{} ", w.len()); }
fn j(k: i32) { let v = (o(k), D(9)); let ([_, Some(y), _], _) = v else { return }; print!("{} ", y.0); }
fn l(k: i32) { let [_, Some(y), _] = o(k) else { return }; print!("{} ", y.0); }
fn m(k: i32) -> Option<()> { let v = o(k); let [_, Some(y), _] = v else { None? }; print!("{} ", y.0); Some(()) }
fn n(k: i32) { let v = o(k); let [_, Some(y), _] = v else { panic!("p") }; print!("{} ", y.0); }
fn main() { let fs: [(&str, fn(i32)); 13] = [("a", a), ("b", b), ("c", c), ("d", d), ("e", e), ("f", f), ("g", g), ("i", i), ("j", j), ("l", l), ("n1", |k| if k > 0 { n(k) }), ("h", |k| h(o(k))), ("m", |k| { m(k); })];
  for (s, f) in fs { for k in 0..2 { print!("{s}{k}: "); f(k); println!(); } } }
