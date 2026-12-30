use std::hint::black_box;
use std::time::Instant;
const N: usize = 40_000;
fn time(what: &str, mut f: impl FnMut() -> usize) {
    let mut best = f64::MAX;
    let mut all = 0;
    for _ in 0..200 { let t = Instant::now(); all += f(); best = best.min(t.elapsed().as_secs_f64()); }
    println!("{what:14} {:.3} {all}", best * 1e9 / N as f64);
}
fn main() {
    let r = black_box(5u32);
    let n = black_box(N);
    let bytes: Vec<u8> = (0..n).map(|i| (i * 7) as u8).collect();
    let words: Vec<u32> = (0..n as u32).map(|i| i.wrapping_mul(2654435761)).collect();
    time("range_u8", || { let v: Vec<u8> = (0..n as u32).map(|i| ((i ^ r).wrapping_mul(2654435761) >> 24) as u8).collect(); black_box(&v).len() });
    time("range_const_u8", || { let v: Vec<u8> = (0..40_000u32).map(|i| ((i ^ r).wrapping_mul(2654435761) >> 24) as u8).collect(); black_box(&v).len() });
    time("index_u8", || { let v: Vec<u8> = (0..n).map(|i| i as u8).collect(); black_box(&v).len() });
    time("bytes_xor", || { let v: Vec<u8> = bytes.iter().map(|b| b ^ 5).collect(); black_box(&v).len() });
    time("bytes_upper", || { let v: Vec<u8> = bytes.iter().map(|b| b.to_ascii_uppercase()).collect(); black_box(&v).len() });
    time("words_u8", || { let v: Vec<u8> = words.iter().map(|w| (w >> 13) as u8).collect(); black_box(&v).len() });
    time("zip_u8", || { let v: Vec<u8> = bytes.iter().zip(&words).map(|(b, w)| *b ^ *w as u8).collect(); black_box(&v).len() });
    time("table_u8", || { let v: Vec<u8> = bytes.iter().map(|b| bytes[*b as usize]).collect(); black_box(&v).len() });
    time("range_u16", || { let v: Vec<u16> = (0..n as u32).map(|i| ((i ^ r).wrapping_mul(2654435761) >> 16) as u16).collect(); black_box(&v).len() });
    time("range_u32", || { let v: Vec<u32> = (0..n as u32).map(|i| (i ^ r).wrapping_mul(2654435761) >> 4).collect(); black_box(&v).len() });
    time("range_u64", || { let v: Vec<u64> = (0..n as u64).map(|i| (i ^ r as u64).wrapping_mul(2654435761) >> 4).collect(); black_box(&v).len() });
    time("range_f64", || { let v: Vec<f64> = (0..n as u32).map(|i| (i ^ r) as f64 * 0.5).collect(); black_box(&v).len() });
    time("extend_u8", || { let mut v: Vec<u8> = Vec::new(); v.extend((0..n as u32).map(|i| ((i ^ r).wrapping_mul(2654435761) >> 24) as u8)); black_box(&v).len() });
}
