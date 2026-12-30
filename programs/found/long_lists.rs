// (Without the optimizer rustc walks through a list to fill it with `U` or to compare it, so that is not here.)
// Lists of up to usize::MAX elements without size: no such length is the number of another variant.
use std::rc::Rc;
#[derive(Debug, Clone, Copy, PartialEq)]
struct U;
#[derive(Debug, Clone, PartialEq)]
enum E { L(Vec<()>), A, B, C(u8) }
#[derive(Debug, Clone, Copy, PartialEq)]
enum R<'a> { S(&'a [()]), A, B, T(&'a [U]), D(u32) }
#[derive(Debug)]
enum Bx { S(Box<[()]>), A, B, R(Rc<[U]>) }
#[inline(never)]
fn some<T>(t: T) -> Option<T> { Some(t) }
#[inline(never)]
fn ok<T>(t: T) -> Result<T, u8> { Ok(t) }
fn n(v: Option<Vec<()>>) -> i128 { match v { Some(v) => v.len() as i128, None => -1 } }
fn s(v: Option<&[()]>) -> i128 { match v { Some(v) => v.len() as i128, None => -1 } }
fn m(v: Option<&mut [U]>) -> i128 { match v { Some(v) => v.len() as i128, None => -1 } }
static BIG: [(); usize::MAX - 64] = [(); usize::MAX - 64];
fn main() {
    let mut all = vec![];
    for k in 0..150usize { all.push(usize::MAX - k) }
    for k in [0usize, 1, 2, 1 << 62, (1 << 63) - 1, 1 << 63, (1 << 63) + 1] { all.push(k); }
    let whole = [(); usize::MAX];
    let us = [U; usize::MAX];
    let mut mu = [U; usize::MAX];
    let mut bad = 0;
    for &k in &all {
        let v = vec![(); k];
        let e = E::L(v.clone());
        let r = [n(some(v.clone())), s(some(&whole[..k])), m(some(&mut mu[..k])), s(some(&v)), n(ok(v.clone()).ok()),
            match &e { E::L(v) => v.len() as i128, _ => -1 },
            match R::S(&whole[..k]) { R::S(v) => v.len() as i128, _ => -1 }, match R::T(&us[..k]) { R::T(v) => v.len() as i128, _ => -1 },
            match some(some(some(v.clone()))) { Some(Some(Some(v))) => v.len() as i128, Some(Some(None)) => -2, Some(None) => -3, None => -4 },
            match some(some(some(&whole[..k]))) { Some(Some(Some(v))) => v.len() as i128, Some(Some(None)) => -2, Some(None) => -3, None => -4 },
        ];
        if r.iter().any(|x| *x != k as i128) { println!("{k}: {r:?}"); bad += 1; }
    }
    println!("bad {bad}");
    println!("{:?} {:?}", n(None), s(None));
    println!("{}", some(&BIG[..]).map_or(0, |b| b.len()));
    println!("{:?}", [R::A, R::B, R::D(5), R::S(&whole[..2])]);
    let mut v: Vec<()> = Vec::new();
    println!("{}", v.len());
    v.push(()); println!("{}", v.len());
    let mut o = Some(v); let t = o.take(); println!("{:?} {:?}", o, t);
    let b = [Bx::A, Bx::B, Bx::S(vec![(); 3].into()), Bx::R(Rc::new([U; 2]))]; println!("{b:?}");
    let b: Box<[()]> = vec![(); usize::MAX - 64].into_boxed_slice(); let b = some(b); println!("{}", b.is_some());
    let b = some(some(vec![(); usize::MAX - 65].into_boxed_slice())); println!("{:?}", b.map(|b| b.map(|b| b.len())));
    let c = E::L(vec![(); usize::MAX - 66]); println!("{} {}", matches!(c.clone(), E::L(_)), E::A == c);
}
