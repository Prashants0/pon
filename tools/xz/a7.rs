// drops and their order on a panic in a thread; nested frames, partial moves, loops, args, temporaries
use std::sync::*; use std::thread;
static LOG: Mutex<Option<Vec<String>>> = Mutex::new(None);
fn log(s: impl Into<String>) { LOG.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert_with(Vec::new).push(s.into()); }
struct D(&'static str, u32);
impl Drop for D { fn drop(&mut self) { log(format!("{}{}{}", self.0, self.1, if thread::panicking() { "!" } else { "" })); } }
struct Two { b: D, a: D }
fn boom(n: u32) -> u32 { if n == 0 { panic!("n is {n}") } n }
#[inline(never)] fn deep(n: u32, x: D, f: f64) -> f64 { let y = D("y", n); let mut t = [n as u64; 9]; t[(n % 9) as usize] = 1; let r = if n == 0 { boom(0) as f64 } else { deep(n - 1, D("x", n), f * 1.5 + x.1 as f64) }; log(format!("no {}", y.1)); r + f + t[3] as f64 }
fn run(name: &'static str, f: impl FnOnce() + Send + 'static) {
    let r = thread::Builder::new().name(name.to_string()).spawn(f).unwrap().join();
    let what = match &r { Ok(()) => "ok".to_string(), Err(e) => e.downcast_ref::<&str>().map(|s| s.to_string()).or_else(|| e.downcast_ref::<String>().cloned()).unwrap_or("?".into()) };
    let l = LOG.lock().unwrap_or_else(|e| e.into_inner()).take().unwrap_or_default(); println!("{name}: {what} {l:?}");
}
fn two(a: D, b: u32, c: D) -> (D, u32, D) { (a, b, c) }
fn main() {
    run("deep", || { deep(4, D("s", 9), 0.5); });
    run("fields", || { let t = Two { a: D("a", 1), b: D("b", 2) }; let D(..) = &t.a; let m = t.a; boom(0); drop(m); drop(t.b); });
    run("vec", || { let mut v = vec![D("v", 1), D("v", 2), D("v", 3)]; let w = v.remove(1); let i = v.len() + 5; v[i].1 = w.1; });
    run("args", || { two(D("p", 1), boom(0), D("q", 2)); });
    run("args2", || { let z = two(D("p", 1), 3, D("q", 2)); let k = [D("k", 1), D("k", boom(z.1 - 3))]; drop(k); });
    run("struct", || { let _s = Two { b: D("b", 1), a: D("a", boom(0)) }; });
    run("loop", || { for d in vec![D("i", 1), D("i", 2), D("i", 3)] { let _l = D("l", d.1); if d.1 == 2 { let e: Result<u32, String> = Err("bad".into()); e.unwrap(); } } });
    run("map", || { let v: Vec<D> = (0..5).map(|i| D("m", 10 + if i == 3 { boom(0) } else { i })).collect(); drop(v); });
    run("box", || { let b: Box<dyn Fn(u32) -> u32> = { let d = D("cap", 1); Box::new(move |x| { boom(x) + d.1 }) }; b(1); b(0); });
    run("opt", || { let mut o = Some(D("o", 1)); let t = o.take(); o = Some(D("o", 2)); let a: Option<u32> = None; a.expect("none here"); drop((t, o)); });
    run("overflow", || { let d = D("d", 1); let v: Vec<u8> = vec![200, 100]; let s: u8 = v.iter().sum(); drop(d); println!("{s}"); });
    run("div", || { let d = D("d", 1); let z = d.1 - 1; let q = 5 / z; drop(d); println!("{q}"); });
    run("assign", || { let mut d = D("old", 1); d = D("new", boom(0)); drop(d); });
    run("assign2", || { let mut d = D("old", 1); println!("{}", d.1); d = D("new", 2); boom(0); drop(d); });
    run("ret", || { let c = || -> D { let _x = D("x", 1); let r = D("r", 2); boom(0); r }; c(); });
    run("match", || { match (D("m", 1), D("n", 2)) { (a, _) if a.1 == 5 => {} (_, b) => { boom(b.1 - 2); } } });
    run("rc", || { let r = std::rc::Rc::new(D("rc", 1)); let r2 = r.clone(); boom((r2.1 - 1) as u32); drop(r); });
    run("str", || { let s = String::from("é"); let d = D("d", 1); println!("{}", &s[1..]); drop(d); });
    run("fine", || { let _a = D("a", 1); let _b = D("b", 2); });
}
