// Lists that take in what an iterator gives: how many items there are, and how much room the list has then. An iterator may
// know how many come and still not be one for which Rust makes the room at once.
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
}
