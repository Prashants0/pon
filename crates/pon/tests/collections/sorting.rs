// Sorting: every length up to 60, small and very large elements, long lists of several patterns.
fn next(s: &mut u64) -> u64 { *s ^= *s << 13; *s ^= *s >> 7; *s ^= *s << 17; *s }
fn sum(v: &[(u32, u32)]) -> u64 { let mut h = 7u64; for x in v { h = h.wrapping_mul(1000003).wrapping_add(x.0 as u64 * 31 + x.1 as u64); } h }
fn main() {
    let mut s = 88172645463325252u64;
    for n in 0..60usize { for kind in 0..6 {
        let mut v: Vec<(u32, u32)> = Vec::new();
        for i in 0..n { let r = next(&mut s); let k = match kind { 0 => r as u32, 1 => (r % 4) as u32, 2 => i as u32, 3 => (n - i) as u32, 4 => 5, _ => (i as u32) ^ (r % 3) as u32 }; v.push((k, i as u32)); }
        let mut a = v.clone(); a.sort_by(|x, y| x.0.cmp(&y.0));
        let mut b = v.clone(); b.sort_by_key(|x| std::cmp::Reverse(x.0));
        let mut c = v.clone(); c.sort_unstable();
        let mut t: Vec<String> = v.iter().map(|x| format!("{}-{}", x.0 % 100, x.1)).collect(); t.sort();
        let mut d = t.clone();
        d.sort_by(|x, y| x.len().cmp(&y.len()).then(y.cmp(x)));
        println!("{n} {kind} {} {} {} {:?} {:?}", sum(&a), sum(&b), sum(&c), t.first(), d.last());
    } }
    for n in [1000usize, 5000, 100000] { for kind in 0..5 {
        let mut v: Vec<(u32, u32)> = (0..n).map(|i| { let r = next(&mut s); (match kind { 0 => r as u32, 1 => (r % 7) as u32, 2 => (i % 100) as u32, 3 => if i % 2 == 0 { i as u32 } else { (n - i) as u32 }, _ => (i as u32) / 3 }, i as u32) }).collect();
        v.sort_by(|x, y| x.0.cmp(&y.0)); println!("{n} {kind} {}", sum(&v));
        v.sort_by(|x, y| (x.1 % 1000).cmp(&(y.1 % 1000)).reverse()); println!("{}", sum(&v));
    } }
    let mut v: Vec<[u8; 524288]> = (0..128usize).map(|i| {
        let mut a = [0u8; 524288];
        let k = if i < 64 { if i % 2 == 0 { i + 1 } else { 64 + i } } else { 2 * (i - 63) };
        a[0] = k as u8;
        a
    }).collect();
    v.sort_by_key(|a| a[0]);
    println!("{}", v.windows(2).all(|w| w[0][0] <= w[1][0]));
}
