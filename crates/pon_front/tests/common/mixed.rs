//! Build a pipeline of transformations on one value. Each stage can feed every
//! other stage. The same bodies run in the interpreter and in both native modes.
use super::kept::Rng;

pub const ITEMS: &str = r#"
mod scale { pub const FACTOR: i32 = 3; pub fn apply(x: i32) -> i32 { x.wrapping_mul(FACTOR) } }
trait ReadN { fn read(&self) -> i32; }
struct Num(i32);
struct P { n: i32 }
impl ReadN for Num { fn read(&self) -> i32 { self.0 } }
impl std::ops::Add for Num {
    type Output = Num;
    fn add(self, b: Num) -> Num { Num(self.0.wrapping_add(b.0)) }
}
fn twice<T: ReadN, F: Fn(i32) -> i32>(x: &T, f: F) -> i32 { f(f(x.read())) }
fn erased(x: &dyn ReadN) -> i32 { x.read() }
struct Trace { left: i32, exact: bool }
impl Iterator for Trace {
    type Item = i32;
    fn next(&mut self) -> Option<i32> {
        print!("n{}", self.left);
        if self.left == 0 { return None }
        self.left -= 1;
        Some(self.left)
    }
    fn size_hint(&self) -> (usize, Option<usize>) {
        let n = self.left as usize;
        print!("h{n}");
        if self.exact { (n, Some(n)) } else { (0, None) }
    }
}
impl Drop for Trace { fn drop(&mut self) { print!("d{}", self.left); } }
fn trace(x: i32) -> Trace { Trace { left: x & 15, exact: x & 16 != 0 } }
"#;

const STAGES: &[&str] = &[
    "twice(&Num(x), move |z| z.wrapping_add(k))",
    "erased(&(Num(x) + Num(k)))",
    "{ let a: Vec<_> = trace(x).skip((k & 3) as usize).take(9).collect(); a.iter().sum::<i32>() }",
    "{ let mut v = Vec::with_capacity((k & 7) as usize); v.extend(trace(x).map(|n| n ^ k)); v.into_iter().fold(0, |s, n| s ^ n) }",
    "{ let mut it = trace(x).chain(trace(k)).peekable(); let first = it.peek().copied().unwrap_or(0); first ^ it.nth((x & 3) as usize).unwrap_or(k) }",
    "{ let mut it = trace(x).zip(trace(k)); let t = it.try_fold(0, |s, (a,b)| if a == b { None } else { Some(s + a + b) }); t.unwrap_or(x) }",
    "scale::apply(x).wrapping_sub(k)",
    "{ let a = vec![x, k, x ^ k]; let f = move || a.iter().copied().rev().skip(1).fold(0i32, |s, v| s.wrapping_add(v)); f() ^ f() }",
    "{ let mut m = std::collections::BTreeMap::new(); for n in [x, k, x] { *m.entry(n).or_insert(0i32) += 1; } m[&x] }",
    "{ let mut s = format!(\"{x:08x}:{k}\"); s.push('é'); s.chars().rev().take(4).map(|c| c as i32).sum::<i32>() }",
    "{ let r = std::rc::Rc::new(std::cell::RefCell::new(x)); let q = r.clone(); *q.borrow_mut() ^= k; let n = *r.borrow(); n }",
    "{ let a = [x, k, x ^ k]; match &a[..] { [a, mid @ .., b] if a < b => mid[0], [a, ..] => *a, _ => k } }",
    "{ let a: Option<Result<(i32, i32), i32>> = if x < k { Some(Ok((x, k))) } else { Some(Err(x)) }; match a { Some(Ok((u, v))) if u < v => u ^ v, Some(Err(n)) => n, _ => 0 } }",
    "'outer: loop { for y in [x, k] { if y < 0 { break 'outer y; } } break k; }",
    "{ let x = x as f64 / 2.0; let x = x + k as f64; x as i32 }",
    "{ let t = (x as u32).rotate_left(k as u32); t.wrapping_add(u32::MAX) as i32 }",
    "{ let v: Vec<_> = (0..4).map(move |n| n ^ x).filter(|v| *v != k).collect(); v.len() as i32 }",
    "{ let mut s = String::from(\"λ\"); s.push_str(&x.to_string()); let f = move |n: i32| format!(\"{s}{n}\"); f(k).len() as i32 }",
    "{ let f: f64 = FLOAT; (f as i32).wrapping_add(x) }",
];

fn number(r: &mut Rng) -> i32 {
    if r.chance(60) { r.pick(&[i32::MIN, i32::MAX, -1, 0, 1, 31, 32, 127, 255]) } else { r.next() as i32 }
}

pub fn body(r: &mut Rng) -> String {
    let mut s = format!("let x: i32 = {}; ", number(r));
    for _ in 0..2 + r.below(5) {
        let k = number(r);
        let stage = r.pick(STAGES).replace("FLOAT", r.pick(&["f64::NAN", "f64::INFINITY", "-0.0", "5e-324", "1.7976931348623157e308"]));
        s += &format!("let k: i32 = {k}; let x = {stage}; println!(\"{{x}}\"); ");
    }
    s
}

// Each mistake uses the generated result and is otherwise independent of
// the pipeline. The expected number also tests the generator against rustc.
pub const MISTAKES: &[(&str, &str)] = &[
    ("E0277", "erased(&x);"),
    ("E0308", "let a: &[i32] = &&[x];"),
    ("E0382", "let a = x.to_string(); let f = move || a.len(); drop(a);"),
    ("E0502", "let mut a = vec![x]; let b = &a[0]; a.push(x); println!(\"{b}\");"),
    ("E0499", "let mut a = x; let b = (&mut a, &mut a);"),
    ("E0596", "let a = vec![x]; a.push(x);"),
    ("E0507", "let a = &x.to_string(); let b = *a;"),
    ("E0282", "let a = Vec::new();"),
    ("E0609", "let a = Num(x).missing;"),
    ("E0599", "Num(x).missing();"),
    ("E0004", "match Some(x) { Some(n) if n > 0 => (), None => () }"),
    ("E0527", "let [a, b] = [x];"),
    ("E0061", "erased(&Num(x), x);"),
    ("E0369", "let a = Num(x) - Num(x);"),
    ("E0107", "let a = Some::<i32, i32>(x);"),
    ("E0605", "let a = Num(x) as i32;"),
    ("E0432", "use Missing::Name;"),
    ("E0571", "for n in [x] { break n; }"),
    ("E0614", "let a = *x;"),
    ("E0005", "let Some(a) = Some(x);"),
    ("E0023", "if let Some(a, b) = Some(x) {}"),
    ("E0026", "let P { m, .. } = P { n: x };"),
    ("E0027", "let P {} = P { n: x };"),
    ("E0062", "let p = P { n: x, n: x };"),
    ("E0063", "let p = P {};"),
    ("E0560", "let p = P { n: x, m: x };"),
    ("E0425", "let a = x + missing;"),
    ("E0618", "let a = x();"),
    ("E0070", "(x + 1) = x;"),
    ("E0600", "let a = -Num(x);"),
    ("E0368", "let mut a = Num(x); a += Num(x);"),
    ("E0384", "let a = x; a = x;"),
    ("E0505", "let a = x.to_string(); let b = &a; drop(a); println!(\"{b}\");"),
];
