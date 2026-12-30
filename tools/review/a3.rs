use std::rc::Rc; use std::collections::*;
#[inline(never)] fn n(k: usize) -> usize { usize::MAX - k }
#[inline(never)] fn big(x: usize) -> (bool, bool, Option<usize>) { let y = x as usize; (y > (1usize << 63), y == usize::MAX - 64, Some(y)) }
fn main() {
    let a = [(); usize::MAX]; let v = vec![(); usize::MAX]; let mut bad = 0; let mut bads = String::new();
    let mut no = |what: &str, k: usize| { bad += 1; if !bads.contains(what) { bads.push_str(&format!("{what}@{k} ")); } };
    for k in (0..300).chain([1 << 62, (1 << 63) - 1, 1 << 63, (1 << 63) + 1]) { let k = n(k);
        if a.iter().nth(k - 1).is_none() { no("nth", k) } if a.iter().nth_back(k - 1).is_none() { no("nth_back", k) }
        if a.get(k - 1).is_none() { no("get", k) } if v.get(k - 1).is_none() { no("vget", k) }
        if a[..k].last().is_none() { no("last", k) } if a[..k].iter().next_back().is_none() { no("next_back", k) } if a[..k].iter().rev().next().is_none() { no("rev", k) }
        if a[k - 1..].first().is_none() { no("first", k) } if a[..k].split_last().is_none() { no("split_last", k) } if v[..k].split_first().is_none() { no("split_first", k) }
        if a.iter().skip(k - 1).next().is_none() { no("skip", k) } if v.iter().nth(k - 1).is_none() { no("vnth", k) }
        if a[..k].iter().enumerate().next_back() != Some((k - 1, &())) { no("enum", k) } if v.chunks(k).next().map(|c| c.len()) != Some(k) { no("chunks", k) } if v.windows(k).next().map(|c| c.len()) != Some(k) { no("windows", k) } if v.chunks_exact(k).next().map(|c| c.len()) != Some(k) { no("chunks_exact", k) } if v.rchunks(k).next().map(|c| c.len()) != Some(k) { no("rchunks", k) }
        if v.split_at_checked(k).map(|(a, b)| (a.len(), b.len())) != Some((k, usize::MAX - k)) { no("split_at", k) } if v.first_chunk::<3>().is_none() { no("fc", k) }
        if v.get(..k).map(|x| x.len()) != Some(k) { no("getr", k) } if (&v[..k], 5).0.iter().size_hint() != (k, Some(k)) { no("hint", k) }
        let mut it = v[..k].iter(); it.next(); if Some(it.as_slice()).map(|s| s.len()) != Some(k - 1) { no("as_slice", k) }
        let o: Option<Vec<()>> = Some(v[..k].to_vec()); if o.as_ref().map(|v| v.len()) != Some(k) { no("vec", k) } if o.clone().is_none() { no("clone", k) } if o.as_deref().map(|v| v.len()) != Some(k) { no("deref", k) } let e: Result<Vec<()>, u8> = Ok(v[..k].to_vec()); if e.is_err() { no("res", k) }
        let b: Option<Box<[()]>> = Some(v[..k].to_vec().into_boxed_slice()); if b.map(|b| b.len()) != Some(k) { no("box", k) } let r: Option<Rc<[()]>> = Some(Rc::from(v[..k].to_vec())); if r.map(|b| b.len()) != Some(k) { no("rc", k) }
        let mut w = vec![Some(&v[..k]), None]; w.swap(0, 1); if w[1].is_none() || w[0].is_some() { no("swap", k) } if w.iter().flatten().count() != 1 { no("flatten", k) }
        let mut m = v.clone(); m.truncate(k); let o = Some(&mut m[..]); if o.is_none() { no("mut", k) } if m.iter_mut().nth(k - 1).is_none() { no("mnth", k) } let q = Some(m); if q.is_none() { no("trunc", k) }
        let d: Option<VecDeque<()>> = Some(VecDeque::from(v[..k].to_vec())); if d.map(|d| d.len()) != Some(k) { no("deque", k) }
        let g: Option<std::vec::IntoIter<()>> = Some(v[..k].to_vec().into_iter()); if g.map(|g| g.len()) != Some(k) { no("intoiter", k) }
    }
    println!("bad {bad} {bads}"); println!("{:?} {:?} {:?} {:?}", big(5), big(usize::MAX), big(usize::MAX - 64), big(1 << 63));
}
