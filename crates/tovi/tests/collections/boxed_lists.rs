// `Box<[T]>`, `Box<str>` and casts to them.
mod p0 { pub fn main() { let b: Box<[i32]> = vec![1, 2, 3].into_boxed_slice(); println!("{} {} {:?}", b.len(), b[1], b); } }
mod p1 { pub fn main() { let mut b: Box<[i32]> = vec![1, 2, 3].into_boxed_slice(); b[1] = 5; b[2] += 1; for x in b.iter_mut() { *x *= 2 } println!("{b:?} {}", b.iter().sum::<i32>()); } }
mod p2 { pub fn main() { let b = vec![0u8; 5].into_boxed_slice(); let c = b.clone(); println!("{:?} {}", c, b == c); } }
mod p3 { pub fn main() { let b: Box<str> = "héllo".into(); println!("{b} {:?} {} {}", b, b.len(), &b[1..3]); } }
mod p4 { pub fn main() { let b: Box<str> = Box::from("abc"); let s: String = b.into_string(); println!("{s}"); } }
mod p5 { pub fn main() { let b = String::from("abc").into_boxed_str(); let s = String::from(b.clone()); println!("{s} {}", b.to_uppercase()); } }
mod p6 { pub fn main() { let b: Box<[String]> = vec!["a".to_string(), "b".to_string()].into_boxed_slice(); let v = b.into_vec(); println!("{v:?}"); } }
mod p7 { pub fn main() { let b: Box<[String]> = Box::new(["a".to_string(), "b".to_string()]); println!("{b:?} {}", b[0]); } }
mod p8 { struct D(i32); impl Drop for D { fn drop(&mut self) { println!("d{}", self.0); } } pub fn main() { let b = vec![D(1), D(2)].into_boxed_slice(); println!("x {}", b.len()); drop(b); println!("y"); let c: Box<[D]> = Box::new([D(3)]); println!("{}", c[0].0); } }
mod p9 { struct S { mem: Box<[u8]>, n: usize } impl S { fn new() -> S { S { mem: vec![0; 16].into_boxed_slice(), n: 0 } } fn put(&mut self, x: u8) { self.mem[self.n] = x; self.n += 1; } } pub fn main() { let mut s = S::new(); s.put(3); s.put(4); println!("{:?} {}", &s.mem[..3], s.mem.len()); } }
mod p10 { fn sum(x: &[i32]) -> i32 { x.iter().sum() } pub fn main() { let b: Box<[i32]> = vec![1, 2].into_boxed_slice(); println!("{} {}", sum(&b), sum(&*b)); } }
mod p11 { fn f(s: &str) -> usize { s.len() } pub fn main() { let b: Box<str> = "abc".into(); println!("{} {} {}", f(&b), &*b == "abc", b.as_ref() == "abc"); } }
mod p12 { pub fn main() { let b: Box<[i32]> = (1..5).collect(); println!("{b:?}"); } }
mod p13 { pub fn main() { let b: Box<[i32]> = vec![1, 2, 3].into(); for x in b.iter() { print!("{x} "); } for x in &b { print!("{x} "); } for x in b { print!("{x} "); } println!(); } }
mod p14 { pub fn main() { let b: Box<[i32]> = Box::new([]); println!("{} {b:?}", b.is_empty()); } }
mod p15 { pub fn main() { let b: Box<[(i32, String)]> = vec![(1, "a".into())].into(); let (n, s) = &b[0]; println!("{n} {s}"); } }
mod p16 { #[derive(Debug, Clone, PartialEq)] enum E { A(Box<str>), B(Box<[E]>) } pub fn main() { let e = E::B(vec![E::A("x".into()), E::B(Box::new([]))].into()); println!("{e:?} {}", e.clone() == e); } }
mod p17 { pub fn main() { let mut b: Box<[i32]> = vec![3, 1, 2].into(); b.sort(); println!("{b:?} {:?} {:?}", b.first(), b.binary_search(&2)); b.swap(0, 2); println!("{b:?}"); } }
mod p18 { pub fn main() { let b: Box<[i32]> = vec![3, 1, 2].into(); match &*b { [a, .., c] => println!("{a} {c}"), _ => {} } if let [x, y, z] = *b { println!("{x}{y}{z}"); } } }
mod p19 { use std::collections::HashMap; pub fn main() { let mut m: HashMap<Box<str>, i32> = HashMap::new(); m.insert("a".into(), 3); println!("{:?} {:?}", m.get("a"), m.get("b")); } }
mod p20 { pub fn main() { let v: Vec<Box<str>> = "a b c".split(' ').map(|s| s.into()).collect(); println!("{v:?} {}", v.iter().map(|s| s.len()).sum::<usize>()); } }
mod p21 { pub fn main() { let v: Vec<Box<str>> = "a b c".split(' ').map(Box::from).collect(); println!("{v:?}"); } }
mod p22 { pub fn main() { let a: Box<str> = "a".into(); let b: Box<str> = "b".into(); println!("{} {:?} {}", a < b, a.cmp(&b), a == b); } }
mod p23 { pub fn main() { let mut b: Box<[i32]> = vec![1, 2].into(); let (x, y) = b.split_at_mut(1); x[0] = y[0]; println!("{b:?}"); } }
mod p24 { pub fn main() { let b: Box<[i32; 3]> = Box::new([1, 2, 3]); let c: Box<[i32]> = b; println!("{c:?}"); } }
mod p25 { pub fn main() { let mut b: Box<[Box<[i32]>]> = vec![vec![0; 2].into_boxed_slice(); 2].into_boxed_slice(); b[1][0] = 3; println!("{b:?}"); } }
mod p26 { pub fn main() { let b: Option<Box<str>> = Some("a".into()); println!("{:?} {}", b.as_deref(), b.is_some()); } }
mod p27 { fn f(x: i32) -> Result<i32, Box<str>> { if x > 1 { Err("big".into()) } else { Ok(x) } } pub fn main() { println!("{:?} {:?}", f(1), f(2)); } }
mod p28 { #[derive(Default, Debug)] struct S { a: Box<str>, b: Box<[i32]> } pub fn main() { println!("{:?}", S::default()); } }
mod p29 { fn f<T: ?Sized + std::fmt::Debug>(b: Box<T>) { println!("{b:?}"); } pub fn main() { f(Box::<str>::from("a")); f::<[i32]>(vec![1].into()); f(Box::new(3)); } }
mod p30 { trait T { fn n(&self) -> usize; } impl T for [i32] { fn n(&self) -> usize { self.len() } } impl T for str { fn n(&self) -> usize { self.len() } } impl<X: T + ?Sized> T for Box<X> { fn n(&self) -> usize { (**self).n() + 10 } } pub fn main() { let a: Box<[i32]> = vec![1].into(); let b: Box<str> = "abc".into(); println!("{} {} {} {}", a.n(), b.n(), T::n(&a), T::n(&b)); } }
mod p31 { pub fn main() { let b: Box<[f64]> = Box::from([1.0, 2.5]); let c: Box<[f64]> = Box::from(&b[1..]); println!("{b:?} {c:?} {}", b[..] == [1.0, 2.5]); } }
mod p32 { pub fn main() { let b: Box<[i32]> = Box::from(vec![1, 2]); let v: Vec<i32> = Vec::from(b); println!("{v:?}"); let v2: Vec<i32> = v.into_boxed_slice().into(); println!("{v2:?}"); } }
mod p33 { pub fn main() { let b: Box<[i32]> = vec![1, 2].into(); let f = move || b.len(); println!("{}", f()); } }
mod p34 { pub fn main() { let b: Box<[u8]> = b"abc".to_vec().into(); println!("{}", String::from_utf8_lossy(&b)); println!("{:?}", std::str::from_utf8(&b)); } }
mod p35 { struct D(i32); impl Drop for D { fn drop(&mut self) { println!("d{}", self.0) } } struct Z; impl Drop for Z { fn drop(&mut self) { println!("z") } } pub fn main() { let a: Box<[Z]> = vec![Z, Z].into_boxed_slice(); println!("{}", a.len()); let v = a.into_vec(); println!("{}", v.len()); drop(v); let b: Box<[D]> = Box::new([D(1), D(2)]); let mut it = b.into_iter(); let x = it.next(); println!("x"); drop(it); println!("y"); drop(x); let e: Box<[D]> = Box::new([]); drop(e); let c: Box<[Z]> = Box::new([Z, Z, Z]); println!("{}", c.len()); } }
mod p36 { fn f(b: Box<[i32]>) -> i32 { b.iter().sum() } fn g<T>(b: Box<[T]>) -> usize { b.len() } fn h<T: Clone>(b: &Box<[T]>, n: usize) -> T { b[n].clone() } pub fn main() { println!("{} {} {}", f(Box::new([1, 2, 3])), g(Box::new([1u8, 2])), g::<String>(Box::new([]))); println!("{}", h(&vec!["a".to_string()].into(), 0)); } }
mod p37 { fn f<T>(b: Box<[T]>) -> usize { b.len() } pub fn main() { let a = Box::new([1, 2, 3]); println!("{}", f(a)); } }
mod p38 { trait T { fn n(&self) -> i32; } struct A; struct B; impl T for A { fn n(&self) -> i32 { 1 } } impl T for B { fn n(&self) -> i32 { 2 } } pub fn main() { let b: Box<[Box<dyn T>]> = Box::new([Box::new(A), Box::new(B)]); println!("{}", b.iter().map(|x| x.n()).sum::<i32>()); } }
mod p39 { trait T { fn n(&self) -> i32; } struct A; struct B; impl T for A { fn n(&self) -> i32 { 1 } } impl T for B { fn n(&self) -> i32 { 2 } } pub fn main() { let b: Box<[Box<dyn T>]> = vec![Box::new(A) as Box<dyn T>, Box::new(B)].into(); println!("{}", b.iter().map(|x| x.n()).sum::<i32>()); } }
mod p40 { pub fn main() { let mut b: Box<[i32]> = vec![3, 1, 2].into_boxed_slice(); b.sort(); b[0] = 9; b.reverse(); b.swap(0, 1); println!("{:?} {} {:?} {:?}", b, b.len(), b.first(), b.iter().max()); for x in b.iter_mut() { *x += 1 } for x in &mut b { *x += 1 } for x in &b { print!("{x} ") } for x in b { print!("{x}, ") } println!(); } }
mod p41 { pub fn main() { let b = Box::new([1, 2]) as Box<[i32]>; let c: Option<Box<[i32]>> = Some(Box::new([1])); println!("{b:?} {c:?}"); } }
mod p42 { fn mk(n: usize) -> Box<[u64]> { if n == 0 { return Box::new([]) } (0..n as u64).collect() } pub fn main() { println!("{:?} {:?}", mk(0), mk(4)); let v: Vec<Box<[u64]>> = (0..3).map(mk).collect(); println!("{v:?}"); } }
mod p43 { pub fn main() { let b: Box<[[i32; 2]]> = Box::new([[1, 2], [3, 4]]); println!("{:?} {}", b, b[1][0]); let [x, y] = b[0]; println!("{x}{y}"); } }
mod p44 { pub fn main() { let s: Box<str> = "héllo".into(); println!("{} {} {:?} {:?}", s.len(), s.chars().count(), s, &s[..1]); match &*s { "héllo" => println!("yes"), _ => println!("no") } let t: String = s.clone().into(); let u = s.into_string(); println!("{}", t == u); } }
mod p45 { fn f(s: &str) -> usize { s.len() } pub fn main() { let s: Box<str> = Box::from("abc"); println!("{} {}", f(&s), s.to_uppercase()); let r: &str = &s; println!("{r}"); let q: &str = s.as_ref(); println!("{}", q == r); println!("{}", &*s == "abc"); println!("{}", *s == *"abc"); } }
mod p46 { use std::collections::{HashSet, BTreeMap}; pub fn main() { let mut h: HashSet<Box<str>> = HashSet::new(); h.insert("x".into()); println!("{} {}", h.contains("x"), h.contains("y")); let mut b: BTreeMap<Box<str>, i32> = BTreeMap::new(); b.insert("k".into(), 1); *b.entry("k".into()).or_insert(0) += 4; println!("{:?} {b:?}", b.get("k")); let mut v: Vec<Box<str>> = vec!["b".into(), "a".into()]; v.sort(); println!("{v:?}"); } }
mod p47 { use std::collections::HashMap; pub fn main() { let mut h: HashMap<Box<[u8]>, i32> = HashMap::new(); h.insert(vec![1, 2].into(), 5); println!("{:?} {:?}", h.get(&[1u8, 2][..]), h.get(&[1u8][..])); } }
mod p48 { pub fn main() { let mut b: Box<[i32]> = Box::new([1, 2]); let c = std::mem::take(&mut b); println!("{b:?} {c:?}"); let d = std::mem::replace(&mut b, Box::new([7])); println!("{b:?} {d:?}"); let mut s: Box<str> = "q".into(); let t = std::mem::take(&mut s); println!("{s:?} {t:?}"); } }
mod p49 { use std::cell::Cell; pub fn main() { let b: Box<[Cell<i32>]> = Box::new([Cell::new(1), Cell::new(2)]); b[0].set(5); println!("{}", b.iter().map(|c| c.get()).sum::<i32>()); } }
mod p50 { #[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Default)] struct S { n: Box<str>, l: Box<[u16]> } pub fn main() { let a = S { n: "a".into(), l: Box::new([1, 2]) }; let b = S { n: "a".into(), l: vec![1, 3].into() }; println!("{:?} {} {:?} {:?} {}", a, a == b, a.cmp(&b), S::default(), a.clone() == a); } }
mod p51 { pub fn main() { let mut v = Vec::with_capacity(100); v.push(1); v.push(2); let b: Box<[i32]> = v.into_boxed_slice(); let mut w = b.into_vec(); w.push(3); println!("{w:?}"); let mut w = Vec::from(Box::new([1u8, 2]) as Box<[u8]>); w.extend([4]); println!("{w:?}"); } }
mod p52 { pub fn main() { let b: Box<[i32]> = Box::new([1, 2, 3]); println!("{:?} {:?}", &b[1..], b.iter().rev().collect::<Vec<_>>()); let (x, y) = b.split_at(1); println!("{x:?}{y:?}"); if let [a, .., c] = &*b { println!("{a}{c}") } if let [a, rest @ ..] = &b[..] { println!("{a}{rest:?}") } } }
mod p53 { pub fn main() { let mut g: Box<[Box<[char]>]> = vec![vec!['.'; 3].into_boxed_slice(); 2].into_boxed_slice(); g[1][2] = '#'; for r in g.iter() { println!("{}", r.iter().collect::<String>()) } } }
mod p54 { pub fn main() { let b: Box<[i32; 3]> = Box::new([1, 2, 3]); let c: Box<[i32; 3]> = b.clone(); println!("{}", c.len() + b.iter().count()); let d: Box<[i32]> = b; println!("{}", d == Box::new([1, 2, 3]) as Box<[i32]>); } }
mod p55 { struct W<T: ?Sized> { n: i32, b: Box<T> } pub fn main() { let w: W<[i32]> = W { n: 1, b: Box::new([4, 5]) }; println!("{} {:?}", w.n, w.b); let w: W<str> = W { n: 2, b: "x".into() }; println!("{} {:?}", w.n, w.b); } }
mod p56 { use std::fmt::Debug; fn p<T: Debug + ?Sized>(x: Box<T>) { println!("{:?}", x) } pub fn main() { p::<[i32]>(Box::new([1, 2])); p::<str>("a".into()); p(Box::new(4)); p::<dyn Debug>(Box::new(5)); let b: Box<[i32]> = vec![8].into(); p(b); } }
mod p57 { pub fn main() { let f: Box<dyn Fn(Box<[i32]>) -> Box<str>> = Box::new(|b| format!("{b:?}").into()); println!("{}", f(Box::new([1, 2]))); let l = |b: Box<[i32]>| b.len(); println!("{}", l(Box::new([1]))); } }
mod p58 { pub fn main() { let b: Box<str> = "a b c".into(); let v: Vec<&str> = b.split(' ').collect(); println!("{v:?} {}", b.replace(' ', "")); let c: Box<[&str]> = b.split(' ').collect(); println!("{c:?}"); let p = b.parse::<i32>().is_err(); println!("{p}"); } }
mod p59 { pub fn main() { let b: Box<str> = "abc".into(); let y: Box<[u8]> = b.into_boxed_bytes(); println!("{y:?}"); let s: Box<str> = 'c'.to_string().into_boxed_str(); println!("{s:>4}|{s:<3}|"); let s: Box<str> = String::new().into(); println!("{}", s.is_empty()); } }
mod p60 { use std::cell::RefCell; struct D<'a>(&'a RefCell<Vec<i32>>, i32); impl Drop for D<'_> { fn drop(&mut self) { self.0.borrow_mut().push(self.1) } } pub fn main() { let l = RefCell::new(vec![]); { let b: Box<[D]> = (0..4).map(|i| D(&l, i)).collect(); let mut b = b; b[2] = D(&l, 9); println!("{:?}", l.borrow()); } println!("{:?}", l.borrow()); } }
mod p61 { pub fn main() { let b: Box<[String]> = vec!["a".to_string(), "b".into()].into(); let v: Vec<String> = b.into_iter().rev().collect(); println!("{v:?}"); let n: Vec<usize> = v.iter().map(|s| s.len()).collect(); println!("{n:?}"); } }
mod p62 { fn f(x: &mut [i32]) { x[0] = 4 } fn g(x: &[i32]) -> i32 { x[0] } pub fn main() { let mut b: Box<[i32]> = Box::new([1, 2]); f(&mut b); println!("{}", g(&b)); f(&mut *b); f(b.as_mut()); println!("{}", g(b.as_ref())); } }
mod p63 { pub fn main() { let b: Box<[i32]> = [1, 2, 3].into_iter().filter(|x| x % 2 == 1).collect(); let c: Box<[i32]> = b.iter().map(|x| x * 2).collect(); println!("{b:?} {c:?} {}", b < c); let r: Result<Box<[i32]>, String> = vec![Ok(1), Err("e".to_string())].into_iter().collect(); println!("{r:?}"); } }
mod p64 { pub fn main() { let b = &[1, 2, 3] as &[i32]; println!("{b:?}"); } }
mod p65 { pub fn main() { let b = &[1.5] as &[f64]; println!("{b:?}"); } }
mod p66 { pub fn main() { let b = &[] as &[i32]; println!("{b:?}"); } }
mod p67 { pub fn main() { let b = Box::new([]) as Box<[i32]>; println!("{b:?}"); } }
mod p68 { pub fn main() { let v = Vec::new(); let b = &v as &[u8]; println!("{b:?}"); } }
mod p69 { pub fn main() { let v = Vec::<u8>::new(); let b = &v as &[u8]; println!("{b:?}"); } }
mod p70 { pub fn main() { let b = &vec![1, 2] as &[i32]; println!("{b:?}"); } }
mod p71 { pub fn main() { let b = &["a".into(), String::new()] as &[String]; println!("{b:?}"); } }
mod p72 { pub fn main() { let b = &["a".into()] as &[String]; println!("{b:?}"); } }
mod p73 { trait T { fn a(&self) -> i32; } impl T for u8 { fn a(&self) -> i32 { 8 } } impl T for i32 { fn a(&self) -> i32 { 32 } } pub fn main() { let b = Box::new(1) as Box<dyn T>; println!("{}", b.a()); let c = [Box::new(1) as Box<dyn T>, Box::new(2u8)]; println!("{}", c.len()); } }
mod p74 { pub fn main() { let b = &[&[1, 2] as &[i32], &[3]] as &[&[i32]]; println!("{b:?}"); } }
mod p75 { pub fn main() { let b = &[Box::new(|x: i32| x + 1) as Box<dyn Fn(i32) -> i32>] as &[Box<dyn Fn(i32) -> i32>]; println!("{}", b[0](1)); } }
mod p76 { pub fn main() { let a = &1 as &i32; println!("{a}"); } }
mod p77 { pub fn main() { let a = &1.5 as &f64; println!("{a}"); } }
mod p78 { pub fn main() { let a = &5u8 as &u8; println!("{a}"); } }
mod p79 { pub fn main() { let x: u8 = 1; let a = &x as &u8 as &dyn std::fmt::Debug; println!("{a:?}"); } }
mod p80 { pub fn main() { let a = &None as &Option<i32>; println!("{a:?}"); } }
fn main() {
    p0::main();
    p1::main();
    p2::main();
    p3::main();
    p4::main();
    p5::main();
    p6::main();
    p7::main();
    p8::main();
    p9::main();
    p10::main();
    p11::main();
    p12::main();
    p13::main();
    p14::main();
    p15::main();
    p16::main();
    p17::main();
    p18::main();
    p19::main();
    p20::main();
    p21::main();
    p22::main();
    p23::main();
    p24::main();
    p25::main();
    p26::main();
    p27::main();
    p28::main();
    p29::main();
    p30::main();
    p31::main();
    p32::main();
    p33::main();
    p34::main();
    p35::main();
    p36::main();
    p37::main();
    p38::main();
    p39::main();
    p40::main();
    p41::main();
    p42::main();
    p43::main();
    p44::main();
    p45::main();
    p46::main();
    p47::main();
    p48::main();
    p49::main();
    p50::main();
    p51::main();
    p52::main();
    p53::main();
    p54::main();
    p55::main();
    p56::main();
    p57::main();
    p58::main();
    p59::main();
    p60::main();
    p61::main();
    p62::main();
    p63::main();
    p64::main();
    p65::main();
    p66::main();
    p67::main();
    p68::main();
    p69::main();
    p70::main();
    p71::main();
    p72::main();
    p73::main();
    p74::main();
    p75::main();
    p76::main();
    p77::main();
    p78::main();
    p79::main();
    p80::main();
}
