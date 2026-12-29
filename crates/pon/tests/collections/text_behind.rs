// Text behind smart pointers, and library types beside a `Box`.
mod p0 { struct S; impl S { fn chars(&self) -> std::vec::IntoIter<char> { vec!['a'].into_iter() } fn bytes(&self) -> std::vec::IntoIter<u8> { vec![1].into_iter() } } pub fn main() { let s = S; println!("{}", s.chars().count()); println!("{:?}", s.chars().next()); println!("{}", s.bytes().count()); for c in s.chars() { println!("{c}") } for (i, c) in s.chars().enumerate() { println!("{i}{c}") } println!("{}", s.bytes().map(|x| x as u32).sum::<u32>()); } }
mod p1 { pub fn main() { let s: Box<String> = Box::new("hello".into()); println!("{}", s.bytes().count()); } }
mod p2 { pub fn main() { let s: Box<String> = Box::new("hello".into()); for c in s.chars() { print!("{c}") } for (i, c) in s.bytes().enumerate() { print!("{i}{c}") } for w in s.split('l') { print!("{w},") } } }
mod p3 { pub fn main() { let s: Box<String> = Box::new("hello".into()); println!("{:?}", s.chars().next()); } }
mod p4 { pub fn main() { let s: Box<String> = Box::new("hello".into()); println!("{:?}", s.chars().last()); println!("{:?}", s.chars().nth(1)); println!("{}", s.bytes().map(|x| x as u32).sum::<u32>()); } }
mod p5 { pub fn main() { let s = std::rc::Rc::new("hello".to_string()); println!("{:?}", s.chars().last()); println!("{:?}", s.chars().nth(1)); println!("{}", s.bytes().map(|x| x as u32).sum::<u32>()); for c in s.chars() { print!("{c}") } println!("{}", s.lines().count()); println!("{}", s.split('l').count()); } }
mod p6 { pub fn main() { let s = std::cell::RefCell::new("hello".to_string()); println!("{:?}", s.borrow().chars().last()); println!("{:?}", s.borrow().chars().nth(1)); println!("{}", s.borrow().chars().count()); println!("{}", s.borrow().split('l').count()); } }
mod p7 { struct P { s: std::rc::Rc<String>, b: Box<String> } pub fn main() { let p = P { s: std::rc::Rc::new("abc".into()), b: Box::new("de".into()) }; println!("{} {} {:?}", p.s.chars().count(), p.b.chars().count(), p.b.chars().next()); } }
mod p8 { pub fn main() { let s: Box<String> = Box::new("hello".into()); let mut b = s.bytes(); println!("{:?}", b.next()); } }
mod p9 { pub fn main() { let s: std::rc::Rc<String> = std::rc::Rc::new("hello".into()); let mut b = s.bytes(); println!("{:?}", b.next()); } }
mod p10 { pub fn main() { let s: Box<String> = Box::new("hello".into()); let mut b = s.char_indices(); println!("{:?}", b.next()); } }
mod p11 { pub fn main() { let s: Box<String> = Box::new("hello".into()); let mut b = s.chars(); println!("{:?}", b.next()); } }
mod p12 { pub fn main() { let s: Box<String> = Box::new("hello".into()); let b = s.as_bytes(); println!("{:?}", b); } }
mod p13 { pub fn main() { let s: Box<String> = Box::new("hello".into()); let b = s.trim(); println!("{:?}", b); } }
mod p14 { pub fn main() { let s: Box<String> = Box::new("hello".into()); let b = s.is_char_boundary(1); println!("{:?}", b); } }
mod p15 { use std::error::Error; fn f(s: &str) -> Result<usize, Box<dyn Error>> { let mut n = 0; for (i, b) in s.char_indices().skip(1) { if b == 'x' { return Err("x".into()) } n += i } Ok(n + s.bytes().map(|b| b as usize).sum::<usize>()) } pub fn main() { println!("{:?} {:?}", f("abc").ok(), f("abx").is_err()); } }
mod p16 { use std::fmt::Debug; #[derive(Debug)] struct S<'a> { x: Box<dyn Debug + 'a> } pub fn main() { let k = 3; let s = S { x: Box::new(&k) }; println!("{s:?}"); } }
mod p17 { trait T { fn a(&self) -> i32; } struct A(i32); impl T for A { fn a(&self) -> i32 { self.0 } } impl PartialEq for dyn T { fn eq(&self, o: &dyn T) -> bool { self.a() == o.a() } } #[derive(Clone, PartialEq, Debug)] struct S<'a> { x: &'a str } pub fn main() { let b: Box<dyn T> = Box::new(A(1)); let c: Box<dyn T> = Box::new(A(1)); println!("{} {:?} {}", *b == *c, S { x: "a" }, "ab".bytes().count()); } }
mod p18 { #[derive(Clone)] struct S<'a> { b: std::str::Bytes<'a> } pub fn main() { let x = Box::new(2); let s = S { b: "ab".bytes() }; println!("{:?} {x}", s.clone().b.next()); } }
mod p19 { pub fn main() { let s: Box<String> = Box::new("a b".into()); let e = "xé".to_string(); for c in e.chars().chain(s.chars()) { print!("{c}") } println!("{}", s.split(' ').count()); let r = std::cell::RefCell::new(String::from("ab")); for c in r.borrow().chars() { println!("{c} {}", r.try_borrow_mut().is_err()); } println!("{}", r.try_borrow_mut().is_ok()); } }
mod p20 { pub fn main() { let r = std::rc::Rc::new(std::cell::RefCell::new(String::from("ab"))); let n = r.borrow().chars().count(); r.borrow_mut().push('c'); println!("{n} {}", r.borrow().chars().count()); let x: Vec<char> = r.borrow().chars().rev().collect(); println!("{x:?}"); let l = r.borrow().chars().next(); println!("{l:?}"); } }
mod p21 { fn f(b: &Box<String>, r: &mut Box<String>) -> usize { r.push('x'); b.chars().count() + r.chars().count() + r.bytes().count() } pub fn main() { println!("{}", f(&Box::new("a".into()), &mut Box::new("bc".into()))); } }
mod p22 { use std::error::Error; fn f() -> Result<i32, Box<dyn Error>> { let mut n = 0; for b in "12".bytes() { n += b as i32 } for (i, _) in "ab".char_indices() { n += i as i32 } Ok(n + "7".parse::<i32>()?) } pub fn main() { println!("{:?}", f().unwrap()); } }
mod p23 { trait T { fn a(&self) -> i32; } impl Clone for Box<dyn T> { fn clone(&self) -> Self { Box::new(self.a()) } } impl T for i32 { fn a(&self) -> i32 { *self } } #[derive(Clone)] struct S { b: Box<dyn T> } pub fn main() { let s = S { b: Box::new(4) }; println!("{} {}", s.clone().b.a(), "xy".bytes().rev().count()); } }
mod p25 { use std::rc::Rc; pub fn main() { let v: Vec<Rc<String>> = vec![Rc::new("ab".into()), Rc::new("cde".into())]; println!("{}", v.iter().map(|s| s.chars().count()).sum::<usize>()); println!("{:?}", v[1].chars().nth(2)); println!("{:?}", v[0].char_indices().last()); for (i, c) in v[1].chars().enumerate() { print!("{i}{c}") } println!(); } }
mod p26 { use std::cell::RefCell; pub fn main() { let r = RefCell::new(String::from("ab")); for c in r.borrow_mut().chars() { print!("{c}{} ", r.try_borrow().is_err()) } println!("{}", r.try_borrow().is_ok()); let n = r.borrow().bytes().count() + r.borrow().chars().count(); r.borrow_mut().push('x'); println!("{n} {}", r.borrow()); } }
mod p27 { struct C { t: Box<&'static str> } pub fn main() { let c = C { t: Box::new("a b") }; println!("{} {:?}", c.t.chars().count(), c.t.split(' ').collect::<Vec<_>>()); let r = &&c; for w in r.t.split_whitespace() { print!("{w}.") } for l in r.t.lines() { print!("{l}.") } println!(); } }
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
    p25::main();
    p26::main();
    p27::main();
}
