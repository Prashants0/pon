// addresses of elements without size: base + index comes near the top
#[inline(never)] fn nth(v: &[()], n: usize) -> Option<&()> { v.iter().nth(n) }
#[inline(never)] fn back(v: &[()], n: usize) -> Option<&()> { v[..n].iter().next_back() }
#[inline(never)] fn keep<'a>(to: &mut Option<&'a ()>, x: Option<&'a ()>) { *to = x }
fn main() {
    let a = [(); usize::MAX]; let v = vec![(); usize::MAX]; let mut bad = [0; 6]; let mut at = usize::MAX;
    for k in 1..400usize { let n = usize::MAX - k; let mut o = None;
        if nth(&a, n).is_none() { bad[0] += 1; at = k } if nth(&v, n).is_none() { bad[1] += 1; at = k }
        if back(&a, n).is_none() { bad[2] += 1 } if back(&v, n).is_none() { bad[3] += 1 }
        keep(&mut o, nth(&v, n)); let l = [o, None]; if l[0].is_none() { bad[4] += 1 }
        let e: Vec<Option<&()>> = v[n..].iter().map(Some).collect(); if e.iter().any(|x| x.is_none()) { bad[5] += 1 }
    }
    println!("{bad:?} {at}");
}
