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
    let few: Vec<(u32, u64)> = (0..n as u32).map(|i| (i, i as u64)).collect();
    time("rev_u8", || { let v: Vec<u8> = bytes.iter().rev().copied().collect(); black_box(&v).len() });
    time("rev_range", || { let v: Vec<u32> = (0..n as u32).rev().map(|i| i * 3).collect(); black_box(&v).len() });
    time("take_u32", || { let v: Vec<u32> = words.iter().take(n - 1).map(|w| w >> 3).collect(); black_box(&v).len() });
    time("skip_u32", || { let v: Vec<u32> = words.iter().skip(1).map(|w| w >> 3).collect(); black_box(&v).len() });
    time("chain_u32", || { let v: Vec<u32> = words[..n / 2].iter().chain(&words[..n / 2]).map(|w| w >> 3).collect(); black_box(&v).len() });
    time("enumerate", || { let v: Vec<u64> = words.iter().enumerate().map(|(i, w)| i as u64 ^ *w as u64).collect(); black_box(&v).len() });
    time("windows", || { let v: Vec<u32> = words.windows(2).map(|w| w[0] ^ w[1]).collect(); black_box(&v).len() });
    time("chunks", || { let v: Vec<u32> = words.chunks(4).map(|w| w[0] ^ w[w.len() - 1]).collect(); black_box(&v).len() });
    time("pairs", || { let v: Vec<u64> = few.iter().map(|p| p.0 as u64 + p.1).collect(); black_box(&v).len() });
    time("into_iter", || { let v: Vec<(u32, u64)> = words.clone().into_iter().map(|w| (w, 1)).collect(); black_box(&v).len() });
    time("zip_f64", || { let v: Vec<u64> = words.iter().zip(&few).map(|(a, b)| *a as u64 * b.1).collect(); black_box(&v).len() });
    time("strings", || { let v: Vec<usize> = few.iter().map(|p| p.1 as usize).take(1000).map(|n| n.to_string().len()).collect(); black_box(&v).len() });
}
