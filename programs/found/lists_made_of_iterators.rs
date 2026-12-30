// `collect` and `extend` ask an iterator how many items there are and then write them without another look at the room.
// So `size_hint` has to be right for each of them, whatever was taken from either end before.
use std::collections::VecDeque;
use std::fmt::Debug;

static mut WRONG: usize = 0;
fn wrong(what: &str, got: &dyn Debug, want: &dyn Debug) {
    unsafe { WRONG += 1 }
    println!("{what}: {got:?} instead of {want:?}");
}

/// All ways to take some items first, and then the rest: one by one, by `collect`, by `extend`, from both ends.
fn check<T: Debug + PartialEq + Clone, I: DoubleEndedIterator<Item = T> + Clone>(what: &str, all: I, mut each: impl FnMut()) {
    for front in 0..5 {
        for back in 0..4 {
            for far in [false, true] {
                let mut it = all.clone();
                if far { if front > 0 { it.nth(front - 1); } if back > 0 { it.nth_back(back - 1); } }
                else { for _ in 0..front { it.next(); } for _ in 0..back { it.next_back(); } }
                let mut want = Vec::new();
                let mut one = it.clone();
                loop { match one.next() { Some(x) => { if want.len() == want.capacity() { want.reserve(7) } want.push(x) } None => break } }
                let hint = it.size_hint();
                if hint != (want.len(), Some(want.len())) { wrong(what, &hint, &want.len()) }
                let made: Vec<T> = it.clone().collect();
                if made != want { wrong(what, &made, &want) }
                if made.capacity() < made.len() { wrong(what, &made.capacity(), &made.len()) }
                let mut more = want.clone();
                more.extend(it.clone());
                if more[..want.len()] != want[..] || more[want.len()..] != want[..] { wrong(what, &more, &want) }
                let mut turned: Vec<T> = it.clone().rev().collect();
                turned.reverse();
                if turned != want { wrong(what, &turned, &want) }
                let few: Vec<T> = it.clone().take(3).collect();
                if few[..] != want[..want.len().min(3)] { wrong(what, &few, &want) }
                let rest: Vec<T> = it.clone().skip(2).collect();
                if rest[..] != want[want.len().min(2)..] { wrong(what, &rest, &want) }
                let twice: Vec<T> = it.clone().chain(it.clone()).collect();
                if twice != more { wrong(what, &twice, &more) }
                let pairs: Vec<(T, T)> = it.clone().zip(it.clone().rev()).collect();
                if pairs.len() != want.len() || !pairs.iter().enumerate().all(|(i, p)| p.0 == want[i] && p.1 == want[want.len() - 1 - i]) { wrong(what, &pairs, &want) }
                let numbered: Vec<(usize, T)> = it.enumerate().collect();
                if !numbered.iter().enumerate().all(|(i, p)| p.0 == i && p.1 == want[i]) || numbered.len() != want.len() { wrong(what, &numbered, &want) }
                each();
            }
        }
    }
}

fn plain() {
    let numbers: Vec<i32> = vec![5, -3, 8, 0, 11, 7, -20, 4, 9, 1, 6];
    let texts: Vec<String> = numbers.iter().map(|n| format!("n{n}")).collect();
    for n in [0usize, 1, 2, 3, 4, 5, 8, 11] {
        let (v, t) = (&numbers[..n], &texts[..n]);
        let mut done = 0;
        check("slice", v.iter(), || done += 1);
        if done != 40 { wrong("turns", &done, &40) }
        check("copied", v.iter().copied(), || ());
        check("cloned", t.iter().cloned(), || ());
        check("map", v.iter().map(|x| x * 2), || ());
        check("wider", v.iter().map(|&x| x as i64 * 3), || ());
        check("narrower", v.iter().map(|&x| x as u8), || ());
        check("float", v.iter().map(|&x| x as f64 / 2.0), || ());
        check("texts", t.iter().map(|s| s.len()), || ());
        check("list", v.to_vec().into_iter(), || ());
        check("list of texts", t.to_vec().into_iter(), || ());
        check("list as wider", v.to_vec().into_iter().map(|x| x as i128), || ());
        check("list as narrower", v.to_vec().into_iter().map(|x| x as i16), || ());
        check("range", 3..3 + n, || ());
        check("range of bytes", 250 - n as u8..250, || ());
        check("signed range", -4i64..n as i64 - 4, || ());
        check("closed range", 1..=n, || ());
        check("closed range to the end", 255 - n as u8..=255, || ());
        check("range as text", (0..n as u32).map(|i| i.to_string()), || ());
        check("windows", v.windows(3), || ());
        check("chunks", v.chunks(3), || ());
        check("chunks from the end", v.rchunks(2), || ());
        check("sums of chunks", v.chunks(4).map(|c| c.iter().sum::<i32>()), || ());
        check("steps", v.iter().step_by(3), || ());
        check("repeated", std::iter::repeat_n(7u16, n), || ());
        check("letters", "a letter or 2"[..n].bytes(), || ());
        let mut ring: VecDeque<i32> = VecDeque::with_capacity(8);
        for x in 0..5 { ring.push_back(x) }
        for x in 0..n as i32 { ring.pop_front(); ring.push_back(x) }
        check("ring", ring.iter(), || ());
        check("ring's items", ring.clone().into_iter(), || ());
        check("part", v.iter().skip(1).take(n / 2 + 1), || ());
        check("ends", v.iter().take(2).chain(v.iter().skip(n.saturating_sub(2))).rev(), || ());
        check("two", v.iter().zip(5..5 + n), || ());
        check("three", v.iter().zip(t).zip(v.iter().rev()), || ());
    }
    check("array", [3u8, 1, 4, 1, 5, 9].into_iter(), || ());
    check("array of texts", ["a", "b", "c", "d"].map(String::from).into_iter(), || ());
    check("empty", [0u32; 0].into_iter(), || ());
    check("no bytes", [(), (), ()].iter(), || ());
    check("items without bytes", [(), (), (), ()].into_iter(), || ());
}

/// The order in which the program sees them, and that a list keeps what it had.
fn order() {
    let mut seen = Vec::new();
    let made: Vec<usize> = (0..6usize).map(|i| { seen.push(i * 10); i + 100 }).collect();
    println!("{made:?} {seen:?}");
    let mut list = vec![String::from("first")];
    list.extend((0..3).map(|i| "x".repeat(i)));
    list.extend(["last"].iter().map(|s| s.to_string()));
    println!("{list:?} {}", list.len());
    let mut a = [1u32, 2, 3, 4, 5];
    let changed: Vec<u32> = a.iter_mut().map(|x| { *x += 10; *x * 2 }).collect();
    println!("{a:?} {changed:?}");
    let parts: Vec<u32> = a.chunks_mut(2).map(|c| { c[0] = 0; c.len() as u32 }).collect();
    println!("{a:?} {parts:?}");
    let mut it = 0..10u8;
    let some: Vec<u8> = it.by_ref().take(4).collect();
    let rest: Vec<u8> = it.collect();
    println!("{some:?} {rest:?}");
    let nested: Vec<Vec<u8>> = (0..4u8).map(|i| (0..i).map(|j| i * j).collect()).collect();
    println!("{nested:?}");
}

/// Sources and lists that begin anywhere, of all lengths near those of vectors, with an end mark on both sides.
fn lengths() {
    macro_rules! of { ($($t:ident)*) => { $(
        let from: Vec<$t> = (0..90u32).map(|i| (i * 37 % 101) as $t).collect();
        for begin in 0..5 {
            for n in 0..80 {
                for had in 0..4 {
                    let part = &from[begin..begin + n];
                    let mut to: Vec<$t> = Vec::with_capacity(had + n + 1);
                    for i in 0..had { to.push(i as $t) }
                    to.extend(part.iter().map(|&x| x + 1 as $t));
                    to.push(77 as $t);
                    let mut fine = to.len() == had + n + 1 && to[had + n] == 77 as $t;
                    for i in 0..had { fine &= to[i] == i as $t }
                    for i in 0..n { fine &= to[had + i] == from[begin + i] + 1 as $t }
                    if !fine { wrong(stringify!($t), &to, &part) }
                    let two: Vec<$t> = part.iter().zip(&from).map(|(a, b)| a + b).collect();
                    let mut fine = two.len() == n;
                    for i in 0..n { fine &= two[i] == from[begin + i] + from[i] }
                    if !fine { wrong(stringify!($t), &two, &part) }
                }
            }
        }
    )* } }
    of!(u8 i16 u16 i32 u32 i64 u64 f32 f64);
}

/// Shifts of all lanes, with and without a sign, into a new list and in sums.
fn shifts() {
    macro_rules! of { ($($t:ident)*) => { $(
        let from: Vec<$t> = (0..70u64).map(|i| (i.wrapping_mul(0x9e37_79b9_7f4a_7c15) >> 7) as $t).collect();
        for n in 0..70 {
            let part = &from[..n];
            let lists: [Vec<$t>; 5] = [part.iter().map(|x| x << 3).collect(), part.iter().map(|x| x >> 1).collect(), part.iter().map(|x| x >> 7).collect(),
                part.iter().map(|x| (x << 5) ^ x).collect(), part.iter().map(|x| x.wrapping_mul(2)).collect()];
            let mut fine = lists.iter().all(|l| l.len() == n);
            let mut sum: $t = 0;
            for i in 0..n {
                let x = from[i];
                fine &= lists[0][i] == x << 3 && lists[1][i] == x >> 1 && lists[2][i] == x >> 7 && lists[3][i] == (x << 5) ^ x && lists[4][i] == x.wrapping_add(x);
                sum = sum.wrapping_add((x << 2) ^ 21);
            }
            fine &= part.iter().fold(0, |s: $t, x| s.wrapping_add((x << 2) ^ 21)) == sum;
            if !fine { wrong(stringify!($t), &lists, &part) }
        }
    )* } }
    of!(u8 i8 u16 i16 u32 i32 u64 i64 usize);
}

fn main() {
    plain();
    order();
    lengths();
    shifts();
    if unsafe { WRONG } == 0 { println!("all right") }
}
