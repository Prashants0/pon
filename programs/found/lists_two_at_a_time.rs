// Lists made from ranges and other lists by what cannot be done in vectors: two items in each turn of the loop, and one
// counter for the range and the length of the list. All short lengths, ranges at both ends of their type, places that overlap.
use std::hint::black_box;
fn mix(h: u64, x: u64) -> u64 { (h ^ x).wrapping_mul(0x100000001b3).rotate_left(23) }
macro_rules! ranges { ($h:ident, $($t:ident)*) => { $(
    for start in [0, 1, 7, $t::MIN, $t::MIN + 1, $t::MAX - 40, $t::MAX / 2 - 3] {
        for n in 0..40 {
            let (from, to) = (black_box(start), black_box(start + n));
            let r = black_box(5 as $t);
            let a: Vec<u8> = (from..to).map(|i| ((i ^ r).wrapping_mul(97 as $t) >> 3) as u8).collect();
            let b: Vec<u64> = (from..to).map(|i| i as u64 / 3).collect();
            let c: Vec<(u16, $t)> = (from..to).map(|i| (i as u16, i)).collect();
            let mut d = vec![1u32, 2];
            d.extend((from..to).map(|i| if i % 3 == 1 { i as u32 } else { 9 }));
            let mut e = Vec::new();
            e.extend((from..to).rev().map(|i| i as i16));
            assert_eq!((a.len(), b.len(), c.len(), d.len(), e.len()), (n as usize, n as usize, n as usize, n as usize + 2, n as usize));
            for x in &a { $h = mix($h, *x as u64) }
            for x in &b { $h = mix($h, *x) }
            for x in &c { $h = mix($h, x.0 as u64 ^ x.1 as u64) }
            for x in &d { $h = mix($h, *x as u64) }
            for x in &e { $h = mix($h, *x as u64) }
        }
        println!("{} {start} {:x}", stringify!($t), $h);
    }
)* } }
#[inline(never)]
fn shift(v: &mut [u32], from: usize, to: usize, n: usize) { for i in 0..n { v[to + i] = v[from + i] / 7 + i as u32 } }
#[inline(never)]
fn table(v: &[u8], t: &[u8; 256]) -> Vec<u8> { v.iter().map(|b| t[*b as usize]).collect() }
#[inline(never)]
fn counted(start: u32, end: u32, out: &mut [u32]) -> usize {
    let (mut i, mut n) = (start, 0);
    while i < end { out[n] = i.count_ones() + i / 5; i += 1; n += 1 }
    n + i as usize
}
fn main() {
    let mut h = 0xcbf29ce484222325u64;
    ranges!(h, u32 i32 u64 i64 usize u16 i16);
    for (from, to) in [(0, 0), (0, 1), (0, 2), (0, 3), (1, 0), (2, 0), (3, 0), (0, 40), (40, 0)] {
        for n in 0..40 {
            let mut v: Vec<u32> = (0..80).map(|i| i * i + 11).collect();
            shift(&mut v, from, to, n);
            for x in &v { h = mix(h, *x as u64) }
        }
        println!("{from} {to} {h:x}");
    }
    let t: [u8; 256] = std::array::from_fn(|i| (i * 37 + 5) as u8);
    let bytes: Vec<u8> = (0..70).map(|i| (i * 11) as u8).collect();
    for n in 0..70 { for x in table(&bytes[n..], &t) { h = mix(h, x as u64) } }
    let mut out = [0; 50];
    for start in [0, 3, u32::MAX - 45] { for n in 0..44 { h = mix(h, counted(start, start + n, &mut out) as u64); for x in out { h = mix(h, x as u64) } } }
    println!("{h:x}");
}
