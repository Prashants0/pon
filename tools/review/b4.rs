// constants, statics, aliasing in release, changing payload while matched
#[derive(Debug, Clone, Copy, PartialEq)] enum E { A(&'static str, bool), B(u8), C, D(&'static [E]), F(fn(i32) -> i32), G(f32, char) }
fn inc(x: i32) -> i32 { x + 1 }
const LIST: [Option<E>; 7] = [None, Some(E::A("k", true)), Some(E::B(9)), Some(E::C), Some(E::D(&[E::C, E::A("", false), E::B(1)])), Some(E::F(inc)), Some(E::G(1.5, '\u{10ffff}'))];
static SL: [Option<Option<E>>; 4] = [None, Some(None), Some(LIST[1]), Some(LIST[4])];
static S1: Option<&'static str> = None; static S2: Option<&'static str> = Some(""); static S3: Option<&&str> = Some(&"in"); static S4: Option<&[()]> = Some(&[(); 5]); static E0: Option<&[u8]> = Some(&[]);
const fn cf(n: u32) -> Option<&'static str> { if n == 0 { None } else { Some("cf") } } const C0: Option<&str> = cf(0); const C1: Option<&str> = cf(1);
const fn walk(mut n: u32) -> Option<Option<bool>> { let mut r = Some(None); while n > 0 { r = match r { None => Some(None), Some(None) => Some(Some(true)), Some(Some(true)) => Some(Some(false)), Some(Some(false)) => None }; n -= 1; } r }
const W: [Option<Option<bool>>; 5] = [walk(0), walk(1), walk(2), walk(3), walk(4)];
const T: (Option<(char, bool)>, Result<bool, char>, Option<Option<u128>>) = (Some(('x', false)), Err('y'), Some(None));
#[inline(never)] fn flip(o: &mut Option<bool>) -> (bool, bool) { let a = o.is_some(); if let Some(b) = o { *b = !*b; } (a, o.is_some()) }
#[inline(never)] fn two(a: &mut Option<bool>, b: &mut Option<char>) -> u32 { let mut n = 0; for i in 0..6 { match a { Some(x) if *x => { *x = false; n += 1 } Some(_) => *a = None, None => *a = Some(i % 2 == 0) } match b { Some(c) => { *c = '\u{10ffff}'; if b.is_none() { n += 100 } if i % 3 == 2 { *b = None } } None => { *b = Some('q'); n += 10 } } } n }
#[inline(never)] fn refs<'a>(v: &'a [u32], o: &mut Option<&'a u32>) -> u32 { let mut s = 0; for x in v { match o { Some(y) => { s += **y * *x; *y = x; } None => *o = Some(x) } if *x == 3 { *o = None } } s }
fn main() {
    for x in &LIST { println!("{x:?}"); if let Some(E::F(f)) = x { println!("{}", f(4)); } } 
    println!("{SL:?} {} {}", SL[2] == Some(LIST[1]), SL[0] == SL[1]); println!("{S1:?} {S2:?} {S3:?} {S4:?} {E0:?} {C0:?} {C1:?} {W:?} {T:?}");
    let i = std::env::args().count(); println!("{:?} {:?}", SL[i], LIST[i + 1]); let mut c = LIST; c[i] = None; c[i - 1] = Some(E::B(0)); println!("{c:?}");
    let mut o = Some(true); println!("{:?} {o:?}", flip(&mut o)); println!("{:?} {o:?}", flip(&mut o)); o = None; println!("{:?} {o:?}", flip(&mut o));
    let mut ch = None; println!("{} {o:?} {ch:?}", two(&mut o, &mut ch)); let mut r = None; println!("{} {r:?}", refs(&[1, 2, 3, 4, 5], &mut r));
    let mut arr = [Some(1u8), None]; for x in arr.iter_mut() { match x { Some(n) => { *n += 1; if *n == 2 { *x = None } } None => *x = Some(0) } } println!("{arr:?}");
    let mut p = Some((1u32, 'a', true)); if let Some((a, b, c)) = &mut p { *a = u32::MAX; *b = '\0'; *c = false; } println!("{p:?}"); if let Some(ref mut t) = p { t.2 = true } let Some((x, .., z)) = p else { panic!() }; println!("{x} {z}");
}
