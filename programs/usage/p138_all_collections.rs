// Typical: each of the collections.
use std::collections::*;
use std::cmp::Ordering;
#[derive(Debug, Clone, PartialEq, PartialOrd, Default)]
struct Emp { name: String, dept: String, pay: f64, years: u8 }
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
enum Kind { A, B(u8), C { x: i16 } }
fn stats(v: &[f64]) -> (f64, f64, f64) { let n = v.len() as f64; let m = v.iter().sum::<f64>() / n; let var = v.iter().map(|x| (x - m).powi(2)).sum::<f64>() / (n - 1.0); let mut s = v.to_vec(); s.sort_by(f64::total_cmp); let k = s.len() / 2; (m, var.sqrt(), if s.len() % 2 == 1 { s[k] } else { (s[k - 1] + s[k]) / 2.0 }) }
fn lcs(a: &str, b: &str) -> String { let (a, b): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect()); let mut t = vec![vec![0usize; b.len() + 1]; a.len() + 1]; for (i, x) in a.iter().enumerate() { for (j, y) in b.iter().enumerate() { t[i + 1][j + 1] = if x == y { t[i][j] + 1 } else { t[i][j + 1].max(t[i + 1][j]) } } } let (mut i, mut j) = (a.len(), b.len()); let mut out = VecDeque::new(); while i > 0 && j > 0 { if a[i - 1] == b[j - 1] { out.push_front(a[i - 1]); i -= 1; j -= 1 } else if t[i - 1][j] >= t[i][j - 1] { i -= 1 } else { j -= 1 } } out.into_iter().collect() }
fn perms<T: Clone>(v: &[T]) -> Vec<Vec<T>> { if v.is_empty() { return vec![vec![]] } (0..v.len()).flat_map(|i| { let mut r = v.to_vec(); let x = r.remove(i); perms(&r).into_iter().map(move |mut p| { p.insert(0, x.clone()); p }) }).collect() }
fn roman(mut n: u32) -> String { const T: [(u32, &str); 13] = [(1000, "M"), (900, "CM"), (500, "D"), (400, "CD"), (100, "C"), (90, "XC"), (50, "L"), (40, "XL"), (10, "X"), (9, "IX"), (5, "V"), (4, "IV"), (1, "I")]; T.iter().fold(String::new(), |mut s, &(v, r)| { while n >= v { s.push_str(r); n -= v } s }) }
fn rle(s: &str) -> String { let mut it = s.chars().peekable(); let mut o = String::new(); while let Some(c) = it.next() { let mut n = 1; while it.next_if_eq(&c).is_some() { n += 1 } if n > 1 { o += &n.to_string() } o.push(c) } o }
fn topo<'a>(deps: &[(&'a str, &'a str)]) -> Result<Vec<&'a str>, Vec<&'a str>> { let mut ind: BTreeMap<&str, usize> = BTreeMap::new(); let mut out: BTreeMap<&str, BTreeSet<&str>> = BTreeMap::new(); for &(a, b) in deps { ind.entry(a).or_default(); if out.entry(a).or_default().insert(b) { *ind.entry(b).or_insert(0) += 1 } } let mut q: VecDeque<_> = ind.iter().filter(|&(_, &n)| n == 0).map(|(&k, _)| k).collect(); let mut r = vec![]; while let Some(k) = q.pop_front() { r.push(k); for d in out.remove(k).unwrap_or_default() { let n = ind.get_mut(d).unwrap(); *n -= 1; if *n == 0 { q.push_back(d) } } } if r.len() == ind.len() { Ok(r) } else { Err(ind.into_iter().filter(|(_, n)| *n > 0).map(|(k, _)| k).collect()) } }
fn main() {
    let mut es: Vec<Emp> = [("Ann", "dev", 90.5, 3), ("Bob", "ops", 70.0, 10), ("Cid", "dev", 120.25, 7), ("Dee", "hr", 55.0, 1), ("Eve", "ops", 70.0, 2)].into_iter().map(|(n, d, pay, years)| Emp { name: n.into(), dept: d.into(), pay, years }).collect();
    es.sort_by(|a, b| b.pay.partial_cmp(&a.pay).unwrap_or(Ordering::Equal).then(a.name.cmp(&b.name)));
    println!("{}", es.iter().map(|e| format!("{:<4}{:>8.2}", e.name, e.pay)).collect::<Vec<_>>().join("\n"));
    let mut by: HashMap<&str, Vec<&Emp>> = HashMap::with_capacity(4); for e in &es { by.entry(&e.dept).or_default().push(e) }
    let mut d: Vec<_> = by.iter().map(|(k, v)| (*k, v.len(), v.iter().map(|e| e.pay).fold(0.0, f64::max))).collect(); d.sort_by_key(|t| (std::cmp::Reverse(t.1), t.0)); println!("{d:?}");
    println!("{:?}", stats(&es.iter().map(|e| e.pay).collect::<Vec<_>>()));
    let (sen, jun): (Vec<_>, Vec<_>) = es.drain(..).partition(|e| e.years >= 3); println!("{} {} {:?}", sen.len(), jun.len(), es);
    let mut v = vec![5, 3, 8, 3, 1, 8, 8, 2]; v.sort(); println!("{:?} {:?} {:?}", v.binary_search(&5), v.binary_search(&4), v.partition_point(|x| *x < 8));
    v.dedup(); v.retain(|x| x % 2 == 1 || *x > 4); v.extend_from_slice(&[7, 7]); v.splice(1..2, [10, 11]); v.rotate_right(1); println!("{v:?} {:?} {:?}", v.first(), v.iter().rposition(|x| *x == 7));
    println!("{:?} {:?} {:?}", v.windows(2).map(|w| w[1] - w[0]).collect::<Vec<i32>>(), v.chunks_exact(2).map(|c| c.iter().product::<i32>()).collect::<Vec<_>>(), v.rchunks(4).next());
    let (l, r) = v.split_at_mut(3); std::mem::swap(&mut l[0], &mut r[0]); l.reverse(); println!("{v:?} {:?} {:?}", v.iter().min_by_key(|x| (**x - 6).abs()), v.iter().copied().reduce(|a, b| a ^ b));
    println!("{:?}", v.iter().scan(0, |s, x| { *s += x; (*s < 40).then_some(*s) }).collect::<Vec<_>>()); println!("{:?}", v.split(|x| *x == 7).map(<[i32]>::to_vec).collect::<Vec<_>>());
    println!("{} {} {:?} {}", lcs("AGGTAB", "GXTXAYB"), roman(1994), perms(&['a', 'b', 'c']).iter().map(|p| p.iter().collect::<String>()).collect::<Vec<_>>(), rle("aaabccdddd"));
    println!("{:?} {:?}", topo(&[("a", "b"), ("b", "c"), ("a", "c"), ("d", "b")]), topo(&[("a", "b"), ("b", "a"), ("x", "a")]));
    let mut ks = [Kind::C { x: -1 }, Kind::B(3), Kind::A, Kind::B(1)]; ks.sort(); println!("{ks:?} {:?}", ks.iter().max());
    let mut h: BinaryHeap<(u32, &str)> = vec![(2, "b"), (9, "z"), (5, "m")].into(); h.push((7, "q")); println!("{:?} {:?} {:?}", h.peek().copied(), h.len(), h.into_sorted_vec());
    let mut m: BTreeMap<i32, char> = (1..=6).zip('a'..).collect(); let hi = m.split_off(&4); m.retain(|k, _| k % 2 == 1); println!("{m:?} {hi:?} {:?} {:?} {:?}", hi.range(5..).next(), m.first_key_value(), hi.last_key_value()); if let Some(mut e) = m.first_entry() { *e.get_mut() = 'Z' } println!("{:?}", m.pop_first());
    let s = "  The rain; in Spain, stays  "; println!("{:?} {:?} {:?} {:?}", s.trim().split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).collect::<Vec<_>>(), s.find("ain"), s.rfind("ain"), s.match_indices("in").map(|(i, _)| i).collect::<Vec<_>>());
    println!("{} {} {:?} {:?}", s.trim_start().replacen("ain", "AIN", 1), "x".repeat(3), "k: v: w".split_once(": "), "a-b_c".split(['-', '_']).rev().collect::<Vec<_>>()); println!("{:?} {:?}", "ß→x".bytes().map(|b| format!("{b:02x}")).collect::<String>(), "tEST".chars().take(1).flat_map(char::to_uppercase).chain("tEST".chars().skip(1).flat_map(char::to_lowercase)).collect::<String>());
    println!("{:?} {:?} {:?} {:?}", 250u8.checked_add(10), 250u8.wrapping_add(10), 250u8.saturating_add(10), 250u8.overflowing_add(10)); println!("{} {} {} {}", 0b1011u8.count_ones(), 40u32.leading_zeros(), u64::MAX.trailing_ones(), 10i32.pow(5).ilog2()); println!("{:.3} {} {} {}", 2f64.ln(), (7.5f64).round(), (-7.5f64).trunc(), f64::EPSILON > 0.0); println!("{:?}", (1..=3).flat_map(|x| (x..=3).map(move |y| (x, y))).filter(|(x, y)| (x + y) % 2 == 0).collect::<Vec<_>>());
    let mut it = (1..10).into_iter(); let a: Vec<_> = it.by_ref().take_while(|x| *x < 4).collect(); println!("{a:?} {:?} {:?}", it.next(), it.step_by(2).last()); println!("{:?}", ["a", "b"].iter().cycle().zip(1..).skip(1).take(3).collect::<Vec<_>>()); println!("{:?} {:?}", [1, 2, 3].iter().is_sorted(), [3, 1].iter().cmp([3, 0].iter()));
}
