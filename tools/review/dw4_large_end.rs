// Large frames, each called where the stack has never been: every page has to be touched in order.
use std::hint::black_box;
#[inline(never)]
fn a<const N: usize>(k: usize) -> u64 { let mut x = [0u64; N]; x[k % N] = k as u64; black_box(&mut x); x[(k * 7) % N] + x[k % N] }
#[inline(never)]
fn b<const N: usize>(k: usize) -> u64 { let mut x = [7u64; N]; let y = black_box(&mut x); y[N - 1] = k as u64; y.len() as u64 + k as u64 }
#[inline(never)]
fn c<const N: usize>(k: usize, s: &str) -> usize { let x = black_box([k as u8; N]); let t = format!("{s}{}", x[k % N]); println!("{t}"); t.len() + x[N - 1] as usize }
#[inline(never)]
fn low<const N: usize>(k: usize) -> usize { let mut x = [0u8; N]; let y = black_box(&mut x); y[0] = k as u8; y[0] as usize + if k == 0 { 0 } else { low::<N>(k - 1) } }
fn main() {
    println!("{} {} {}", a::<120>(3), a::<130>(4), a::<500>(5));
    println!("{} {} {}", a::<520>(3), a::<1000>(4), a::<1030>(5));
    println!("{} {} {}", b::<100>(3), b::<600>(4), b::<3000>(5));
    println!("{} {} {}", c::<900>(3, "a"), c::<1100>(4, "b"), c::<4000>(5, "c"));
    println!("{} {} {}", c::<4096>(3, "a"), c::<4200>(4, "b"), c::<8192>(5, "c"));
    println!("{} {} {}", c::<16384>(3, "a"), c::<16400>(4, "b"), c::<20481>(5, "c"));
    println!("{} {}", b::<30000>(3), a::<60000>(4));
    println!("{} {} {}", low::<1000>(20), low::<3000>(20), low::<4096>(20));
    println!("{} {}", low::<5000>(100), low::<17000>(100));
    println!("{}", c::<3000000>(3, "a"));
    println!("{}", low::<70000>(1_000_000));
}
