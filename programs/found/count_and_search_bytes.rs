// Counting and searching bytes at every length and start: many at once must find what one after the other does.
const HOW: [&str; 12] = ["==", "!=", "<", "<=", ">", ">=", "i <", "i >=", "less <", "less >=", "into u32", "from 1"];

fn at_once(how: usize, s: &[u8], x: u8) -> usize {
    let mut n = 0;
    match how {
        0 => for &b in s { if b == x { n += 1 } },
        1 => for &b in s { if b != x { n += 1 } },
        2 => for &b in s { if b < x { n += 1 } },
        3 => for &b in s { if b <= x { n += 1 } },
        4 => for &b in s { if b > x { n += 1 } },
        5 => for i in 0..s.len() { if s[i] >= x { n += 1 } },
        6 => n = s.iter().filter(|&&b| (b as i8) < x as i8).count(),
        7 => for i in 0..s.len() { if s[i] as i8 >= x as i8 { n += 1 } },
        8 => for i in 0..s.len() { n += (x > s[i]) as usize },
        9 => for i in 0..s.len() { n += (x <= s[i]) as usize },
        10 => { let mut k = 0u32; for &b in s { if b == x { k += 1 } } n = k as usize }
        _ => for i in 1..s.len() { if s[i] == x { n += 1 } },
    }
    n
}

/// `sum` makes it a loop with two results, which stays a loop over single bytes.
fn one_by_one(how: usize, s: &[u8], x: u8, sum: &mut u64) -> usize {
    let mut n = 0;
    for (i, &b) in s.iter().enumerate() {
        let (p, q) = (b as i8, x as i8);
        let yes = match how { 0 | 10 => b == x, 1 => b != x, 2 | 8 => b < x, 3 => b <= x, 4 => b > x, 5 | 9 => b >= x, 6 => p < q, 7 => p >= q, _ => i > 0 && b == x };
        if yes { n += 1; *sum = sum.wrapping_mul(31) ^ i as u64 }
    }
    n
}

fn last(s: &[u8], x: u8) -> Option<usize> {
    let mut i = s.len();
    while i > 0 { i -= 1; if s[i] == x { return Some(i) } }
    None
}

fn chars(s: &[u8], sum: &mut u64) -> usize {
    let mut n = 0;
    for &b in s { if b & 0xC0 != 0x80 { n += 1; *sum = sum.wrapping_mul(33) ^ b as u64 } }
    n
}

fn main() {
    let (mut r, mut sum) = (12345u32, 7u64);
    let mut next = |n: u32| { r = r.wrapping_mul(1664525).wrapping_add(1013904223); (r >> 16) % n };
    let bytes: Vec<u8> = (0..256).map(|_| [0, 1, 10, 65, 127, 128, 129, 192, 200, 255][next(10) as usize]).collect();
    let mut found = 0;
    for from in 0..16 {
        for len in (0..=70).chain([79, 80, 81, 95, 96, 97, 127, 128, 129, 130, 143, 144, 145, 146, 191, 192, 193, 194, 209, 210, 240]) {
            let s = &bytes[from..from + len];
            for how in 0..HOW.len() {
                for x in [0, 10, 127, 128, 129, 255] {
                    let (a, b) = (at_once(how, s, x), one_by_one(how, s, x, &mut sum));
                    if a != b { println!("{} {x} from {from} of {len}: {a}, not {b}", HOW[how]) }
                    found += a;
                }
            }
        }
    }
    println!("{found} {sum}");

    // Texts with characters of one to four bytes, cut where one begins. The searched one may be missing, or the first or last.
    let text: String = (0..200).map(|_| ['a', 'b', '\n', 'ß', '€', '😀'][next(6) as usize]).collect();
    let plain: String = (0..260).map(|i| if i % 97 == 5 { '\n' } else { 'x' }).collect();
    for t in [&text, &plain] {
        for (from, _) in t.char_indices().take(24) {
            for (to, _) in t.char_indices().filter(|p| p.0 >= from) {
                let s = &t[from..to];
                let b = s.as_bytes();
                let (n, m) = (s.chars().count(), chars(b, &mut sum));
                if n != m { println!("{n} characters, not {m}, in {s:?}") }
                for c in ['\n', 'a', 'x', '?'] {
                    let (p, q) = (s.rfind(c), last(b, c as u8));
                    if p != q { println!("{c:?} at {p:?}, not {q:?}, in {s:?}") }
                    let (p, q) = (s.matches(c).count(), one_by_one(0, b, c as u8, &mut sum));
                    if p != q { println!("{p} times {c:?}, not {q}, in {s:?}") }
                    let l = s.rsplit(c).next().map_or(0, |l| l.chars().count());
                    let k = chars(&b[last(b, c as u8).map_or(0, |i| i + 1)..], &mut sum);
                    if l != k { println!("{l} characters behind {c:?}, not {k}, in {s:?}") }
                }
            }
        }
    }
    println!("{sum}");
}
