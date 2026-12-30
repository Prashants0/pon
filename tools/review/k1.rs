#[inline(never)] fn nth(v: &[()], n: usize) -> Option<&()> { v.iter().nth(n) }
fn main() {
    let a = [(); usize::MAX]; let v = vec![(); usize::MAX]; let mut bad = 0;
    for s in [&a[..], &v[..]] {
        let base = usize::from_str_radix(&format!("{:p}", &s[0])[2..], 16).unwrap();
        for k in 64..140 { let n = usize::MAX - k - base; let l = [nth(s, n), None]; if l[0].is_none() || nth(s, n).is_none() || l.iter().flatten().count() != 1 { bad += 1 } }
    }
    println!("{bad}");
}
