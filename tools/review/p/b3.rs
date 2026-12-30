// mixed layouts through every path, at various register counts
#[derive(Debug, Clone, Copy, PartialEq, PartialOrd)] struct P1 { x: f32, b: bool }
#[derive(Debug, Clone, Copy, PartialEq, PartialOrd)] struct P2 { x: u32, k: K, b: bool }
#[derive(Debug, Clone, Copy, PartialEq, PartialOrd)] enum K { A, B, C }
#[derive(Debug, Clone, Copy, PartialEq, PartialOrd)] enum A1 { P(P1), U(u32), N, I(i16, i16) }
#[derive(Debug, Clone, Copy, PartialEq, PartialOrd)] enum A2 { P(P2), F(f32), G(u16), N }
#[derive(Debug, Clone, Copy, PartialEq, PartialOrd)] enum A3 { P(f64, char), U(u64), I(i32, f32), B(u8), N }
#[derive(Debug, Clone, Copy, PartialEq, PartialOrd)] enum A4 { X((i64, bool)), Y(f64), Z(u8, u8, u8) }
#[derive(Debug, Clone, Copy, PartialEq, PartialOrd)] enum A5 { X([(u16, bool); 2]), Y(f32), Z(u8) }
#[derive(Debug, Clone, Copy, PartialEq, PartialOrd)] struct Q<T> { a: Option<T>, b: Option<Option<T>>, c: Result<T, Option<T>> }
#[inline(never)] fn pick<T>(n: usize, a: T, b: T) -> T { if n % 2 == 0 { a } else { b } }
#[inline(never)] fn wrap<T>(n: usize, a: T) -> Option<Option<Option<T>>> { match n % 4 { 0 => None, 1 => Some(None), 2 => Some(Some(None)), _ => Some(Some(Some(a))) } }
#[inline(never)] fn change<T: Copy>(o: &mut Option<T>, a: T) -> bool { let was = o.is_some(); *o = match *o { None => Some(a), Some(_) => None }; was }
fn go<T: Copy + std::fmt::Debug + PartialEq + PartialOrd>(all: &[T]) {
    let n = all.len(); let mut v = vec![]; let mut arr = [None; 5]; let mut nest = [[None; 2]; 3];
    for i in 0..4 * n {
        let w = wrap(i, all[i % n]); println!("{w:?} {:?}", w.map(|x| x.map(|y| y.is_some()))); v.push(w);
        arr[i % 5] = if i % 3 == 0 { None } else { Some(all[i % n]) }; let was = change(&mut arr[(i + 1) % 5], all[(i + 2) % n]); nest[i % 3][i % 2] = arr[i % 4]; nest.swap(0, 2);
        let q = Q { a: pick(i, None, Some(all[i % n])), b: pick(i / 2, Some(None), None), c: pick(i, Err(None), Err(Some(all[(i + 1) % n]))) }; let q2 = Q { c: Ok(all[i % n]), ..q };
        println!("{was} {arr:?} {q:?} {q2:?} {} {:?}", q == q2, q.partial_cmp(&q2));
    }
    println!("{nest:?} {}", v.iter().filter(|x| **x == Some(None)).count());
    for a in all { for b in all { print!("{}{:?} ", Some(*a) == Some(*b), Some(*a).partial_cmp(&Some(*b))); } } println!();
    let mut late = None; for (i, a) in all.iter().enumerate() { let t = (i as u8, late, Some(*a)); late = t.2; println!("{t:?}"); if i % 2 == 1 { late = None } } println!("{late:?}");
    let f = |i: usize| -> Option<T> { if i < n { Some(all[i]) } else { None } }; println!("{:?} {:?}", f(0), f(n)); let g: Box<dyn Fn(usize) -> Option<Option<T>>> = Box::new(move |i| if i == 0 { None } else { Some(late) }); println!("{:?} {:?}", g(0), g(1));
}
fn main() {
    go(&[A1::P(P1 { x: 1.5, b: true }), A1::P(P1 { x: -2.5, b: false }), A1::U(7), A1::N, A1::I(-1, 300)]);
    go(&[A2::P(P2 { x: 9, k: K::C, b: true }), A2::P(P2 { x: 9, k: K::A, b: false }), A2::F(2.5), A2::G(65535), A2::N]);
    go(&[A3::P(1.25, 'x'), A3::P(-0.0, '\u{10ffff}'), A3::U(u64::MAX), A3::I(-1, 0.5), A3::B(200), A3::N]);
    go(&[A4::X((-1, true)), A4::X((5, false)), A4::Y(0.1), A4::Z(1, 2, 255)]);
    go(&[A5::X([(1, true), (2, false)]), A5::X([(65535, false), (2, true)]), A5::Y(1.0), A5::Z(255)]);
}
