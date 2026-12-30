#[inline(never)]
fn nth(v: &[()], n: usize) -> Option<&()> { v.iter().nth(n) }
fn main() {
    let v = vec![(); usize::MAX];
    for k in 2..300 { let n = usize::MAX - k; if nth(&v, n).is_none() { println!("nth {k}"); } if v[..=n].iter().next_back().is_none() { println!("back {k}"); } }
    println!("end");
}
