// How much room a list has after it took in what an iterator gives: as much as with rustc, and never less than there are items.
// At the end iterators of which `size_hint` can say one item too few, because there are more than fit into a `usize`.
use std::iter::repeat_n;
fn show(n: u32, v: &Vec<u32>, w: &Vec<u32>) {
    assert!(v.len() <= v.capacity() && w.len() <= w.capacity());
    println!("{n}: {} {} {} {}, {:?} {:?}", v.len(), v.capacity(), w.len(), w.capacity(), v.iter().max(), w.iter().take(3).collect::<Vec<_>>());
}
macro_rules! both { ($n:expr, $($with:expr),* => $i:expr) => {{ $({
    let v: Vec<u32> = $i.collect();
    let mut w: Vec<u32> = $with;
    w.extend($i);
    show($n, &v, &w);
})* }} }
macro_rules! all { ($n:expr, $i:expr) => { both!($n, vec![], vec![1, 2, 3], Vec::with_capacity(10), Vec::with_capacity(100) => $i) } }
fn main() {
    for len in [0u32, 1, 2, 3, 4, 5, 40] {
        let a: Vec<u32> = (0..len).collect();
        let s: Vec<String> = a.iter().map(|i| format!("{i}")).collect();
        all!(0, a.clone().into_iter().skip(1));
        all!(1, a.iter().rev().skip(1).copied());
        all!(2, a.iter().take(30).skip(1).cloned());
        all!(3, (0..len).rev().skip(1));
        all!(4, (1..=len).skip(1));
        all!(5, repeat_n(7, len as usize).skip(1));
        all!(6, a.iter().chain(&a).skip(1).copied());
        all!(7, a.iter().skip(1).chain(a.iter().rev().skip(1)).copied());
        all!(8, a.iter().zip(a.iter().rev().skip(1)).map(|(x, y)| x + y));
        all!(9, a.iter().rev().skip(1).zip(&a).map(|(x, y)| x + y));
        all!(10, a.iter().rev().skip(1).rev().copied());
        all!(11, a.iter().rev().skip(1).take(30).copied());
        all!(12, a.iter().rev().skip(1).enumerate().map(|(i, x)| x + i as u32));
        all!(13, a.iter().skip(1).copied());
        all!(14, a.iter().chain(&a).copied());
        all!(15, a.chunks(3).rev().skip(1).map(|c| c[0]));
        all!(16, a.windows(3).skip(1).map(|c| c[0]));
        all!(17, "some text of many bytes".bytes().rev().skip(len as usize).map(|b| b as u32));
        all!(18, a.iter().map(|x| x + 1).rev().skip(1));
        all!(19, a.iter().copied().enumerate().skip(1).map(|p| p.1));
        let mut t = vec![String::new()];
        t.extend(s.clone().into_iter().skip(1));
        t.extend(s.iter().rev().skip(1).cloned());
        t.extend(repeat_n(String::from("x"), len as usize).skip(1));
        println!("{} {} {:?}", t.len(), t.capacity(), t.last());
    }
    let b = usize::MAX;
    let show = |v: Vec<usize>| println!("{} {} {:?}", v.len(), v.capacity(), &v[..v.len().min(4)]);
    show((0..=b).skip(b - 2).collect());
    show((0..=b).rev().skip(b - 2).collect());
    show((0..=b).skip(b).collect());
    show((0..=b).skip(b - 40).take(100).collect());
    show((0..=b).skip(b - 40).enumerate().map(|(i, x)| x ^ i).collect());
    show((0..=b).skip(b - 40).zip(0..=b).map(|p| p.0 - p.1).collect());
    show((i64::MIN..=i64::MAX).skip(b - 40).map(|x| x as usize).collect());
    show((0..=b).step_by(b).collect());
    show((0..=b).step_by(b).chain(0..3).collect());
    let mut v = vec![5];
    v.extend((0..=b).skip(b - 40));
    v.extend((0..=b).step_by(b));
    show(v);
    let mut r = 0..=b;
    r.nth_back(b - 9);
    show(r.rev().collect());
}
