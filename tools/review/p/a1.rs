#[inline(never)] fn some(v: &[()], n: usize) -> Option<&[()]> { Some(&v[..n]) }
#[inline(never)] fn vsome(n: usize) -> Option<Vec<()>> { Some(vec![(); n]) }
#[inline(never)] fn two(v: &[()], n: usize) -> Option<Option<&[()]>> { Some(Some(&v[..n])) }
enum E<'a> { S(&'a [()]), A, B, C }
#[inline(never)] fn e(v: &[()], n: usize) -> E<'_> { E::S(&v[..n]) }
fn main() {
    let a = [(); usize::MAX];
    let v = vec![(); usize::MAX];
    println!("{}", v.len());
    let mut bad = 0;
    for k in 0..400usize {
        let n = usize::MAX - k;
        match some(&a, n) { Some(s) => if s.len() != n { bad += 1 }, None => { bad += 1; if bad < 4 { println!("None at -{k}") } } }
        match some(&v, n) { Some(s) => if s.len() != n { bad += 1 }, None => bad += 1 }
        match two(&v, n) { Some(Some(s)) => if s.len() != n { bad += 1 }, _ => bad += 1 }
        match vsome(n) { Some(s) => if s.len() != n { bad += 1 }, None => { bad += 1; if bad < 9 { println!("Vec None at -{k}") } } }
        match e(&a, n) { E::S(s) => if s.len() != n { bad += 1 }, _ => bad += 1 }
    }
    println!("bad {bad}");
    println!("{:?}", vsome(1 << 63).map(|v| v.len()));
    println!("{:?}", v.get(..usize::MAX - 64).is_some());
    println!("{:?}", v.split_at_checked(usize::MAX - 64).is_some());
    println!("{:?}", v.chunks(usize::MAX - 64).next().is_some());
}
