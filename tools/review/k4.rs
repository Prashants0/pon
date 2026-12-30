#[inline(never)] fn nth(v: &[()], n: usize) -> Option<&()> { v.iter().nth(n) }
#[inline(never)] fn mid(v: &[()], n: usize) -> Option<&()> { let mut i = v[n..].iter(); i.next() }
struct K<'a> { o: Option<&'a ()>, n: usize }
#[inline(never)] fn keep(v: &[()], n: usize) -> Vec<K<'_>> { vec![K { o: v.iter().nth(n), n }, K { o: v.get(n), n }, K { o: v[..=n].last(), n }, K { o: v[..=n].iter().next_back(), n }] }
fn main() { let v = vec![(); usize::MAX]; let mut b = [0; 6]; for k in 2..300 { let n = usize::MAX - k; b[0] += nth(&v, n).is_none() as u32; b[1] += mid(&v, n).is_none() as u32; for (i, x) in keep(&v, n).iter().enumerate() { b[2 + i] += (x.o.is_none() || x.n != n) as u32; } } println!("{b:?}"); }
