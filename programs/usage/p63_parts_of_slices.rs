// Parts of slices that are arrays, and what else slices, vectors, options and results can do.
use std::collections::TryReserveError;
fn grow(v: &mut Vec<u32>, n: usize) -> Result<(), TryReserveError> { v.try_reserve(n)?; v.try_reserve_exact(n + 1)?; v.push(1); Ok(()) }
#[derive(Debug, Clone, PartialEq)] struct N(String);
fn main() {
    let v = vec![1, 2, 3, 4, 5, 6, 7];
    println!("{:?} {:?} {:?}", v.first_chunk::<3>(), v.last_chunk::<2>(), v.first_chunk::<8>());
    if let Some([a, b]) = v.first_chunk() { println!("{a} {b}") }
    println!("{:?} {:?} {:?}", v.split_first_chunk::<2>(), v.split_last_chunk::<2>(), v.split_last_chunk::<9>());
    println!("{:?} {:?} {:?}", v.first_chunk::<0>(), v.last_chunk::<0>(), v.split_first_chunk::<7>());
    println!("{:?} {:?}", v.as_array::<7>(), v.as_array::<6>());
    println!("{:?} {:?}", v.as_chunks::<3>(), v.as_rchunks::<3>());
    let (c, r) = v.as_chunks::<2>(); println!("{} {r:?}", c.iter().map(|[a, b]| a * b).sum::<i32>());
    let mut w = v.clone();
    w.first_chunk_mut::<2>().unwrap()[1] = 20; w.last_chunk_mut::<2>().unwrap()[1] = 70;
    { let (a, b) = w.split_first_chunk_mut::<1>().unwrap(); a[0] += b[0]; b[1] += 1; let (b, a) = w.split_last_chunk_mut::<1>().unwrap(); a[0] += b[0]; b[2] += 1; }
    { let (c, r) = w.as_chunks_mut::<3>(); c[1][2] = 9; r[0] = 8; let (r, c) = w.as_rchunks_mut::<3>(); c[0][0] += 1; r[0] += 1; }
    if let Some(a) = w.as_mut_array::<7>() { a.swap(0, 6) }
    println!("{w:?}");
    for [a, b, c] in v.array_windows() { print!("{} ", a + b - c) }
    println!("{} {:?} {:?}", v.array_windows::<3>().len(), v.array_windows::<4>().rev().next(), v.array_windows::<8>().next());
    let mut g = vec![1, 1, 2, 3, 3, 3, 1];
    for (i, part) in g.chunk_by_mut(|a, b| a == b).enumerate() { part[0] += 10 * i as i32; if i == 2 { part.reverse() } }
    println!("{g:?}");
    let mut it = g.chunk_by_mut(|a, b| a <= b); println!("{:?} {:?} {:?}", it.next_back(), it.next(), it.size_hint());
    let mut n = [N("a".into()), N("b".into())]; n.clone_from_slice(&[N("c".into()), N("d".into())]); println!("{n:?}");
    println!("{:?} {:?} {:?}", [1, 2].repeat(3), v[..2].repeat(0), b"ab".repeat(2));
    println!("{:?}", [[1, 2], [3, 4]].as_flattened());
    let mut m = vec![[1, 2], [3, 4]]; m.as_flattened_mut()[3] = 9; println!("{m:?} {:?}", m.clone().into_flattened());
    println!("{:?}", vec![[N("x".into()), N("y".into())], [N("z".into()), N("w".into())]].into_flattened());
    let mut a = [N("p".into()), N("q".into())]; println!("{:?} {}", a.each_ref(), a.each_ref().map(|x| x.0.len()).iter().sum::<usize>());
    for x in a.each_mut() { x.0.push('!') } a.as_mut_slice()[0].0.push('?'); println!("{a:?}");
    let mut p = vec![1]; *p.push_mut(2) += 5; *p.insert_mut(0, 3) *= 2; println!("{p:?}");
    let l: &'static mut [i32] = p.leak(); l[0] = 1; println!("{l:?}");
    let mut t = vec![]; println!("{:?} {:?}", grow(&mut t, 10), grow(&mut t, usize::MAX));
    let e = grow(&mut t, usize::MAX / 2).unwrap_err(); println!("{e} | {e:?} {}", e == e.clone());
    let mut o: Option<i32> = None; *o.get_or_insert_default() += 3; println!("{o:?} {:?} {:?}", o.as_slice(), None::<i32>.as_slice());
    for x in o.as_mut_slice() { *x += 1 } println!("{o:?} {} {}", o.map_or_default(|x| x * 2), None::<i32>.map_or_default(|x| x * 2));
    let r: Result<i32, String> = Ok(2); println!("{} {}", r.clone().map_or_default(|x| x + 1), Err::<i32, _>(1).map_or_default(|x| x + 1));
    println!("{:?} {:?} {:?}", Ok::<Result<i32, String>, String>(r).flatten(), Ok::<Result<i32, i32>, i32>(Err(1)).flatten(), Err::<Result<i32, i32>, i32>(2).flatten());
    println!("{:?} {:?} {:?}", true.ok_or(1), false.ok_or("no"), false.ok_or_else(|| 5));
}
