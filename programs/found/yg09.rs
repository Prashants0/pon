// An enum put together in its own place while a reference in it was still needed.
#[derive(Debug, Clone, Copy)]
enum D<'a> { A(i32, i32), B(i32, i32), R(&'a i32) }
fn inc(p: &i32) -> i32 { *p + 1 }
fn f1(x: &mut D) { match x { D::A(n, m) => { *x = D::B(*m, *n) } D::B(n, m) => { *x = D::A(inc(m), inc(n)) } D::R(r) => { *x = D::B(inc(r), 7) } } }
fn f2(x: &mut D) { if let D::A(n, m) = x { *x = D::A(m.wrapping_add(1), n.wrapping_mul(3)) } }
fn f3(x: &mut D) { if let D::R(r) = x { *x = D::A(r.wrapping_add(1), 2) } }
#[derive(Debug, Clone, Copy)] struct P { a: i64, b: i64 }
fn main() {
    let k = 9; let mut d = D::A(1, 2);
    f1(&mut d); println!("{:?}", d); f1(&mut d); println!("{:?}", d); f2(&mut d); println!("{:?}", d);
    d = D::R(&k); f1(&mut d); println!("{:?}", d); d = D::R(&k); f3(&mut d); println!("{:?}", d);
    let mut p = P { a: 1, b: 2 }; let P { a, b } = &p; p = P { a: *b, b: *a }; println!("{:?}", p);
    let mut t = (1, 2, 3); let (x, y, z) = &t; t = (*z, *y, *x); println!("{:?}", t);
    let mut q = [1, 2, 3]; let [x, _, z] = &q; q = [*z, 0, *x]; println!("{:?}", q);
    let mut e = D::A(3, 4); if let D::A(ref n, ref m) = e { e = D::A(*m, *n) } println!("{:?}", e);
}
