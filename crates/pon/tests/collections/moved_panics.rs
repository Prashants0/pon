//! Panics while values are partly moved. Used by `unwind.rs`, with a number for the case.
struct D(i32); impl Drop for D { fn drop(&mut self) { println!("  d{}", self.0); if self.0 % 100 == 66 { panic!("sixty-six") } } }
struct P { a: D, b: D, c: D }
struct Q { p: P, o: Option<D>, v: Vec<D>, x: [D; 2] }
enum E { A(D, D), B(D) }
fn d(i: i32) -> D { D(i) }
fn p(a: i32, b: i32, c: i32) -> P { P { a: D(a), b: D(b), c: D(c) } }
fn q(k: i32) -> Q { Q { p: p(1, 2, 3), o: Some(d(4)), v: vec![d(5), d(k)], x: [d(7), d(8)] } }
fn eat<T>(_: T) { println!("  eat") }
fn boom<T>(_t: T) { panic!("boom") }
fn fail() -> D { panic!("fail") }
fn two(_a: D, _b: D) {}
fn cases(k: i32) {
    match k {
        0 => { let x = p(1, 2, 3); boom(x.b) }
        1 => { let x = p(66, 2, 3); eat(x.b) }
        2 => { let x = p(1, 66, 3); eat(x.a) }
        3 => { let x = q(6); eat(x.p.a); let y = x.x; boom(y) }
        4 => { let x = q(66); eat(x.p.c); eat(x.o) }
        5 => { let x = p(1, 2, 3); two(x.a, fail()) }
        6 => { let mut x = p(1, 2, 66); x.c = d(4); eat(x.a) }
        7 => { let mut x = p(1, 2, 3); eat(x.a); x.a = fail(); }
        8 => { let mut x = p(1, 66, 3); eat(x.a); x = p(4, 5, 6); eat(x.c) }
        9 => { let b = Box::new(p(1, 66, 3)); eat(b.a) }
        10 => { let b = Box::new(p(1, 2, 3)); boom(b.a) }
        11 => { let b = Box::new(q(66)); let r = *b; eat(r.x) }
        12 => { let e = if k > 5 { E::A(d(1), d(66)) } else { E::B(d(2)) }; match e { E::A(x, _) => boom(x), E::B(x) => eat(x) } }
        13 => { let e = E::A(d(66), d(2)); if let E::A(_, y) = e { eat(y) } }
        14 => { let [a, b, c] = [d(1), d(66), d(3)]; eat(b); drop((a, c)) }
        15 => { let x = [d(1), d(2), d(66)]; let [a, ..] = x; boom(a) }
        16 => { for i in 0..3 { let x = p(i, 100 + i * 33, 3); if i == 1 { eat(x.a) } } }
        17 => { let x = p(1, 2, 3); let f = move || { eat(x.a); panic!("in") }; f() }
        18 => { let x = p(1, 2, 3); let f = move || { let y = x; eat(y.a); if k > 0 { panic!("in") } }; f() }
        19 => { let t = (d(1), String::from("s"), d(66), d(4)); let (a, s, ..) = t; println!("  {s}"); eat(a) }
        20 => { let x = p(1, 2, 3); let y = P { a: d(9), ..x }; boom(y) }
        21 => { let x = p(1, 2, 66); let y = P { a: x.a, b: x.b, c: d(5) }; eat(y) }
        22 => { let x; let y = d(1); if k == 22 { x = d(2); eat(x); boom(y) } }
        23 => { let a: [D; 4] = std::array::from_fn(|i| if i == 2 { panic!("f") } else { d(i as i32) }); eat(a) }
        24 => { let a = [d(1), d(2), d(3), d(4)].map(|x| if x.0 == 2 { panic!("m") } else { d(x.0 + 10) }); eat(a) }
        25 => { let v = vec![d(1), d(66), d(3)]; let mut i = v.into_iter(); eat(i.next()) }
        26 => { let mut i = [d(1), d(2), d(66), d(4)].into_iter(); eat(i.next()); eat(i.next_back()) }
        27 => { let mut v = vec![d(1), d(66), d(3), d(4)]; v.retain(|x| x.0 == 1 || x.0 == 4); }
        28 => { let mut m: std::collections::BTreeMap<i32, D> = (0..4).map(|i| (i, d(if i == 2 { 66 } else { i }))).collect(); eat(m.remove(&0)); let mut i = m.into_iter(); eat(i.next()) }
        29 => { let mut x = d(66); let y = std::mem::replace(&mut x, d(1)); x = y; x = d(5); eat(x) }
        30 => { let mut o = Some(p(1, 2, 3)); if let Some(P { a, .. }) = o { eat(a); o = None; boom(o) } }
        31 => { let r: Result<D, (D, D)> = Err((d(1), d(66))); match r { Ok(x) => eat(x), Err((x, _)) => boom(x) } }
        _ => println!("  none"),
    }
}
fn main() { let k = std::env::args().nth(1).unwrap().parse().unwrap(); println!("{k}"); let r = std::thread::spawn(move || cases(k)).join(); println!("  {}", r.is_err()) }
