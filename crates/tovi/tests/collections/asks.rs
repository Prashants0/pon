// How often iterators ask others for an item, and what they do after the end: `take` over those that go on, `zip` with
// one side that is too short, and comparing two.
use std::collections::{BTreeSet, HashSet, VecDeque};
#[derive(Clone)]
struct G(i32);
impl Iterator for G { type Item = i32; fn next(&mut self) -> Option<i32> { self.0 += 1; if self.0 % 4 == 0 { None } else { Some(self.0) } } }

fn takes<I: Iterator<Item = i32>>(make: impl Fn() -> I) {
    for n in [4, 5, 7] {
        for how in 0..15 {
            let mut t = make().take(n);
            match how {
                0 => print!("{:?}", t.find(|x| *x == 99)),
                1 => print!("{:?}", t.any(|x| x == 99)),
                2 => print!("{:?}", t.all(|x| x < 99)),
                3 => print!("{:?}", t.position(|x| x == 99)),
                4 => print!("{:?}", t.find_map(|x| if x == 99 { Some(1) } else { None })),
                5 => print!("{:?}", t.try_fold(0i32, |a, x| a.checked_add(x))),
                6 => print!("{:?}", t.nth(9)),
                7 => print!("{:?}", t.next()),
                8 => print!("{:?}", t.by_ref().count()),
                9 => print!("{:?}", t.by_ref().collect::<Vec<_>>()),
                10 => print!("{:?}", t.by_ref().map(|x| x + 1).find(|x| *x == 99)),
                11 => print!("{:?}", t.by_ref().eq([1, 2, 3])),
                12 => print!("{:?}", t.by_ref().max()),
                13 => print!("{:?}", t.by_ref().take(3).find(|x| *x == 99)),
                _ => print!("{:?}", t.by_ref().skip(1).find(|x| *x == 99)),
            }
            print!(" {:?}", t.size_hint());
            for _ in 0..8 { print!(" {:?}", t.next()) }
            println!();
        }
    }
}

fn zips<A: IntoIterator<Item = i32>>(a: impl Fn() -> A) {
    zip_with(&a, || 0..0); zip_with(&a, || 0..1); zip_with(&a, || 0..5); zip_with(&a, || 0..=0); zip_with(&a, || vec![7]); zip_with(&a, || [7; 0]); zip_with(&a, || Some(3));
}
fn zip_with<A: IntoIterator<Item = i32>, B: IntoIterator<Item = i32>>(a: &impl Fn() -> A, b: impl Fn() -> B) {
    for how in 0..14 {
        let (mut c, mut d) = (0, 0);
        { let mut z = a().into_iter().map(|x| { c += 1; x }).zip(b().into_iter().map(|x| { d += 1; x })); zipped(&mut z, how) }
        { let z = a().into_iter().map(|x| { c += 100; x }).zip(b()); all(z, how) }
        println!(" {c} {d}");
    }
}
fn zipped<I: Iterator<Item = (i32, i32)>>(z: &mut I, how: i32) {
    match how { 0 => print!("{:?}", z.nth(1)), 1 => print!("{}", z.any(|p| p.0 == 9)), 2 => for p in z { print!("{p:?}") }, _ => for _ in 0..how { print!("{:?}", z.next()) } }
}
fn all<I: Iterator<Item = (i32, i32)>>(z: I, how: i32) {
    match how {
        0 => print!("{:?}", z.collect::<HashSet<_>>().len()), 1 => print!("{:?}", z.map(|p| p.0).collect::<BTreeSet<_>>().len()), 2 => print!("{:?}", z.collect::<VecDeque<_>>().len()),
        3 => print!("{}", z.map(|p| if p.0 > 1 { 'a' } else { 'b' }).collect::<String>()), 4 => print!("{:?}", z.unzip::<i32, i32, Vec<_>, Vec<_>>()), 5 => print!("{}", z.count()),
        6 => print!("{:?}", z.last()), 7 => print!("{}", z.map(|p| p.0).sum::<i32>()), 8 => z.for_each(|p| print!("{p:?}")), 9 => print!("{:?}", z.max()),
        10 => { let mut v = vec![(0, 0)]; v.extend(z); print!("{v:?}") } 11 => print!("{}", z.fold(5, |a, p| a - p.0)), 12 => print!("{:?}", z.min_by_key(|p| p.1)), _ => for p in z { print!("{p:?}") },
    }
}

fn eqs<A: IntoIterator<Item = i32>>(a: impl Fn() -> A) {
    eq_with(&a, || [1, 2, 3]); eq_with(&a, || vec![1, 2]); eq_with(&a, || 1..4); eq_with(&a, || 1..); eq_with(&a, || vec![0, 1, 2].into_iter().skip(1)); eq_with(&a, || vec![1, 2, 3].into_iter().step_by(1)); eq_with(&a, || G(0));
}
fn eq_with<A: IntoIterator<Item = i32>, B: IntoIterator<Item = i32>>(a: &impl Fn() -> A, b: impl Fn() -> B) {
    let (a, b) = (|| a().into_iter().map(|x| { print!("a"); x }), || b().into_iter().map(|x| { print!("b"); x }));
    println!(" {} {} {:?} {:?} {}", a().eq(b()), a().ne(b()), a().cmp(b()), a().partial_cmp(b()), a().eq(b().chain(9..10)));
}

fn main() {
    let mut g = G(0);
    for n in [4, 5, 7] { println!("{:?} {:?} {:?}", (&mut g).take(n).find(|x| *x == 99), g.by_ref().take(n).any(|x| x == 99), g.next()) }
    takes(|| G(0)); takes(|| G(0).map(|x| x + 1)); takes(|| { let mut n = 0; std::iter::from_fn(move || { n += 1; if n % 4 == 0 { None } else { Some(n) } }) });
    takes(|| (1..20).map_while(|x| if x % 4 == 0 { None } else { Some(x) })); takes(|| (1..20).scan(0, |s, x| { *s += x; if x % 4 == 0 { None } else { Some(*s) } }));
    takes(|| G(0).take_while(|x| *x < 9)); takes(|| Box::new(G(0)) as Box<dyn Iterator<Item = i32>>); takes(|| G(0).fuse()); takes(|| (5..7).chain(G(0))); takes(|| 1..4);
    zips(|| [4, 5, 6]); zips(|| vec![4, 5, 6]); zips(|| 4..7); zips(|| 4..=6); zips(|| [4, 5, 6].into_iter().rev()); zips(|| vec![4, 5, 6].into_iter().skip(1)); zips(|| std::iter::repeat_n(1, 3));
    zips(|| std::iter::once(1)); zips(|| vec!["a".to_string(), "b".to_string()].into_iter().map(|x| x.len() as i32)); zips(|| (1i128..4).map(|x| x as i32)); zips(|| G(0));
    zips(|| { let list: &'static [i32] = &[4, 5, 6]; list.iter().copied() });
    eqs(|| [1, 2, 3]); eqs(|| 1..=3); eqs(|| vec![1, 2, 3].into_iter().step_by(1)); eqs(|| G(0));
}
