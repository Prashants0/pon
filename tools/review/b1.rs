// uninhabited, zero-size, single variants, reprs, casts, big discriminants
use std::cmp::Ordering; use std::convert::Infallible; use std::collections::*;
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)] enum Void {}
#[derive(Debug, Clone, PartialEq)] enum One { A(u32, bool) }
#[derive(Debug, Clone, PartialEq)] enum Un { A(u32), B(Void), C(Void, u64), D }
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)] #[repr(u8)] enum R8 { A = 3, B = 255, C = 0 }
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)] #[repr(i8)] enum Ri { A = -128, B = 127, C = 0 }
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)] #[repr(u64)] enum R64 { A = u64::MAX, B = 1, C = 0 }
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)] #[repr(i64)] enum I64 { A = i64::MIN, B = -65, C = -1, D = 0 }
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)] enum Far { P = -3, Q = 70000, R = 5 }
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)] enum Single { Only }
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)] enum SingleD { Only = 9 }
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)] #[repr(u8)] enum Pay { A(u8, u32) = 7, B(bool) = 2, C = 200 }
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)] enum N { A(bool), B, C, D(()), E }
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)] enum Mid { A, B, C(char, u8), D, E(u8) }
#[inline(never)] fn id<T>(x: T) -> T { x }
#[inline(never)] fn opt<T>(c: bool, x: T) -> Option<T> { if c { Some(x) } else { None } }
fn all<T: std::fmt::Debug + Copy + Ord + std::hash::Hash>(xs: &[T]) {
    let mut os: Vec<Option<T>> = xs.iter().map(|x| Some(*x)).collect(); os.push(None); os.insert(0, None);
    println!("{os:?}"); os.sort(); println!("{os:?}"); os.sort_by(|a, b| b.cmp(a)); os.dedup(); println!("{os:?}");
    let mut oo: Vec<Option<Option<T>>> = os.iter().map(|x| Some(*x)).collect(); oo.push(None); oo.sort_unstable(); println!("{oo:?} {:?}", oo.iter().max());
    for a in &oo { for b in &oo { print!("{}{}", a.cmp(b) as i8, (a == b) as u8); } } println!();
    let h: HashMap<Option<Option<T>>, usize> = oo.iter().copied().zip(0..).collect(); let mut g: Vec<_> = h.into_iter().collect(); g.sort(); println!("{g:?}");
    let s: HashSet<Option<T>> = os.iter().copied().collect(); println!("{} {}", s.len(), os.iter().all(|x| s.contains(x)));
    let b: BTreeSet<Option<T>> = os.iter().copied().collect(); println!("{b:?}");
    let t: Vec<(Option<T>, Result<T, Option<T>>)> = os.iter().map(|x| (*x, x.ok_or(None))).collect(); println!("{t:?}");
}
fn main() {
    println!("{:?} {:?}", id(One::A(3, true)), opt(true, One::A(1, false)));
    println!("{:?} {:?} {:?}", id(Un::A(3)), id(Un::D), opt(false, Un::D));
    match id(Un::D) { Un::A(x) => println!("{x}"), Un::D => println!("d"), Un::B(v) => match v {}, Un::C(v, _) => match v {} }
    let r: Result<u32, Infallible> = id(Ok(4)); let Ok(x) = r; println!("{x} {:?} {}", r, r.is_err());
    let r: Result<Void, u8> = id(Err(4)); println!("{:?} {}", r, r.is_ok()); let Err(e) = r; println!("{e}");
    let mut o: Option<Infallible> = None; println!("{:?} {:?} {}", o.take(), o, o.is_some());
    let mut z: Option<()> = Some(()); println!("{:?}", z.take()); println!("{:?}", z.replace(())); println!("{z:?}");
    let mut w: Option<Result<(), Void>> = Some(Ok(())); println!("{:?} {:?}", w.take(), w);
    for x in [R8::A, R8::B, R8::C] { print!("{} {} {} ", x as u8, x as i32, x as i8); } println!();
    for x in [Ri::A, Ri::B, Ri::C] { print!("{} {} {} ", x as i8, x as u8, x as i64); } println!();
    for x in [R64::A, R64::B, R64::C] { print!("{} {} {} ", x as u64, x as i32, x as u128); } println!();
    for x in [I64::A, I64::B, I64::C, I64::D] { print!("{} {} {} ", x as i64, x as i32, x as i128); } println!();
    for x in [Far::P, Far::Q, Far::R] { print!("{} {} {} ", x as i64, x as u8, x as u16); } println!("{} {}", Single::Only as i32, SingleD::Only as u8);
    all(&[R8::A, R8::B, R8::C]); all(&[Ri::A, Ri::B, Ri::C]); all(&[R64::A, R64::B, R64::C]); all(&[I64::A, I64::B, I64::C, I64::D]);
    all(&[Far::P, Far::Q, Far::R]); all(&[Single::Only]); all(&[SingleD::Only]); all(&[Pay::A(1, 2), Pay::B(true), Pay::B(false), Pay::C]);
    all(&[N::A(true), N::A(false), N::B, N::C, N::D(()), N::E]); all(&[Mid::A, Mid::B, Mid::C('x', 1), Mid::C('\u{10ffff}', 0), Mid::D, Mid::E(0), Mid::E(255)]);
    all(&[Ordering::Less, Ordering::Equal, Ordering::Greater]); all(&[true, false]); all(&['a', '\0', '\u{10ffff}']); all(&[(), ()]); all(&[u128::MAX, 0]);
    all(&[usize::MAX, usize::MAX - 64, usize::MAX - 65, usize::MAX - 128]); all(&["", "abc"]); all(&[&7u8, &9]);
    all(&[std::num::NonZeroU8::MIN, std::num::NonZeroU8::MAX]); all(&[std::num::NonZeroI64::MIN, std::num::NonZeroI64::MAX, std::num::NonZeroI64::new(-65).unwrap()]);
    all(&[[true; 3], [false, true, false]]); all(&[(true, 1u64), (false, u64::MAX)]); all(&[([Some(true), None], 'c'), ([None, None], 'd')]);
}
