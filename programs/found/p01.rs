// SLOWER than before (output right): a short sum over an expression. n = 64: tovi26 1403M instructions, 296M cycles; tovi27 2375M, 678M; rustc 214M, 46M.
// Op::Vector always takes 64 bytes and needs one element more, so u8 below 65, u16 below 33, u32 below 17 elements run one by one;
// before, these sums were unrolled by 8 from 9 elements on. (`reduction` is not tried once `plan` has found a vector.)
// See: tovi26 / tovi27 build --release p01.tovi -o x; /usr/bin/time -l ./x 64     (also 16, 32)
// Repair: at most 16 elements at a time: one packet for 8-bit lanes, two for 16-bit, four for the others.
fn sum(a: &[u8], k: u8) -> u8 { let mut s = 0u8; for x in a { s = s.wrapping_add(x ^ k); } s }
fn main() {
    let n = std::env::args().nth(1).map_or(64, |x| x.parse().unwrap());
    let a: Vec<u8> = (0..300).map(|x| x as u8).collect();
    let mut s = 0u64;
    for i in 0..5_000_000usize { s += sum(&a[i & 1..][..n], i as u8) as u64; }
    println!("{s}");
}
