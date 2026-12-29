// NOT FASTER, though this is the usual way to write it (output right): `a.iter_mut().zip(b)` stays scalar.
// f (zip) 634M cycles, g (same work with an index) 123M, rustc 116M / 106M. Sums over zip and slices of Cell stay scalar too.
// See: pon27 build --release p03.pon -o x; time ./x; time ./x other
// (These numbers are for 300_000 rounds; there are fewer now, because a debug build needed almost all of the time a test has.)
fn f(a: &mut [u32], b: &[u32], x: u32) { for (u, v) in a.iter_mut().zip(b) { *u = (*v ^ x).wrapping_add(*u); } }
fn g(a: &mut [u32], b: &[u32], x: u32) { let n = a.len().min(b.len()); let (a, b) = (&mut a[..n], &b[..n]); for i in 0..n { a[i] = (b[i] ^ x).wrapping_add(a[i]); } }
fn main() {
    let which = std::env::args().count();
    let mut a: Vec<u32> = (0..1000).collect(); let b = a.clone();
    for i in 0..60_000u32 { if which == 1 { f(&mut a, &b, i) } else { g(&mut a, &b, i) } }
    println!("{}", a[7]);
}
