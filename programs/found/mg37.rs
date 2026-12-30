#![allow(warnings)]
#[derive(Debug)] pub struct D(u8); impl Drop for D { fn drop(&mut self) { println!("d{}", self.0) } }
#[derive(Debug)] pub struct P { n: i32, d: D } #[derive(Debug)] pub struct W { s: String, d: D, b: [u8; 3] } #[derive(Debug)] pub struct H { a: u8, v: Vec<u8>, s: String }
mod wsx { use super::*; pub type T = W; pub type E = String; pub type R = Result<T, E>; pub struct S { n: u8, r: R } pub enum F { G(E), N(u8) } impl From<E> for F { fn from(e: E) -> F { F::G(e) } }
fn unwrap(r: R) -> T { r.unwrap() }
fn expect(r: R) -> T { r.expect("e") }
fn ask(r: R) -> R { let x = r?; println!("got {}", x.d.0); Ok(x) }
fn conv(r: R) -> Result<T, F> { let x = r?; Ok(x) }
fn ok(r: R) -> Option<T> { r.ok() }
fn err(r: R) -> Option<E> { r.err() }
fn or(r: R) -> T { r.unwrap_or(W { s: String::from("abc"), d: D(7), b: [1; 3] }) }
fn local() -> T { let r: R = Ok(W { s: String::from("abc"), d: D(7), b: [1; 3] }); let y = r.unwrap(); y }
fn map(r: R) -> Option<u8> { r.map(|x| x.d.0).ok() }
fn iflet(r: R) -> Option<T> { if let Ok(x) = r { Some(x) } else { None } }
fn letelse(r: R) -> Option<T> { let Ok(x) = r else { return None }; Some(x) }
fn field(s: S) -> Option<T> { s.r.ok() }
fn uerr(r: Result<E, T>) -> T { r.unwrap_err() }
fn swap(r: R) -> Result<E, T> { match r { Ok(x) => Err(x), Err(e) => Ok(e) } }
fn and(r: R) -> R { r.and(Ok(W { s: String::from("abc"), d: D(7), b: [1; 3] })) }
fn orr(r: R) -> R { r.or(Ok(W { s: String::from("abc"), d: D(7), b: [1; 3] })) }
fn oror(r: R) -> Option<T> { let o = Some(r); o?.ok() }
pub fn go() { let s = |x: T| println!("= {}", x.d.0); s(unwrap(Ok(W { s: String::from("abc"), d: D(7), b: [1; 3] }))); s(expect(Ok(W { s: String::from("abc"), d: D(7), b: [1; 3] }))); s(or(Ok(W { s: String::from("abc"), d: D(7), b: [1; 3] }))); s(or(Err(String::from("err")))); s(local()); s(uerr(Err(W { s: String::from("abc"), d: D(7), b: [1; 3] }))); if let Ok(x) = ask(Ok(W { s: String::from("abc"), d: D(7), b: [1; 3] })) { s(x) } if let Ok(x) = conv(Ok(W { s: String::from("abc"), d: D(7), b: [1; 3] })) { s(x) } if let Some(x) = ok(Ok(W { s: String::from("abc"), d: D(7), b: [1; 3] })) { s(x) } println!("{}", err(Ok(W { s: String::from("abc"), d: D(7), b: [1; 3] })).is_some()); println!("{:?}", map(Ok(W { s: String::from("abc"), d: D(7), b: [1; 3] }))); if let Some(x) = iflet(Ok(W { s: String::from("abc"), d: D(7), b: [1; 3] })) { s(x) } if let Some(x) = letelse(Ok(W { s: String::from("abc"), d: D(7), b: [1; 3] })) { s(x) } if let Some(x) = field(S { n: 1, r: Ok(W { s: String::from("abc"), d: D(7), b: [1; 3] }) }) { s(x) } if let Err(x) = swap(Ok(W { s: String::from("abc"), d: D(7), b: [1; 3] })) { s(x) } if let Ok(x) = and(Ok(W { s: String::from("abc"), d: D(7), b: [1; 3] })) { s(x) } if let Ok(x) = orr(Ok(W { s: String::from("abc"), d: D(7), b: [1; 3] })) { s(x) } if let Some(x) = oror(Ok(W { s: String::from("abc"), d: D(7), b: [1; 3] })) { s(x) } if let Ok(x) = ask(Err(String::from("err"))) { s(x) } if let Ok(x) = conv(Err(String::from("err"))) { s(x) } if let Some(x) = ok(Err(String::from("err"))) { s(x) } println!("{}", err(Err(String::from("err"))).is_some()); println!("{:?}", map(Err(String::from("err")))); if let Some(x) = iflet(Err(String::from("err"))) { s(x) } if let Some(x) = letelse(Err(String::from("err"))) { s(x) } if let Some(x) = field(S { n: 1, r: Err(String::from("err")) }) { s(x) } if let Err(x) = swap(Err(String::from("err"))) { s(x) } if let Ok(x) = and(Err(String::from("err"))) { s(x) } if let Ok(x) = orr(Err(String::from("err"))) { s(x) } if let Some(x) = oror(Err(String::from("err"))) { s(x) }  } }
mod wvx { use super::*; pub type T = W; pub type E = Vec<D>; pub type R = Result<T, E>; pub struct S { n: u8, r: R } pub enum F { G(E), N(u8) } impl From<E> for F { fn from(e: E) -> F { F::G(e) } }
fn unwrap(r: R) -> T { r.unwrap() }
fn expect(r: R) -> T { r.expect("e") }
fn ask(r: R) -> R { let x = r?; println!("got {}", x.d.0); Ok(x) }
fn conv(r: R) -> Result<T, F> { let x = r?; Ok(x) }
fn ok(r: R) -> Option<T> { r.ok() }
fn err(r: R) -> Option<E> { r.err() }
fn or(r: R) -> T { r.unwrap_or(W { s: String::from("abc"), d: D(7), b: [1; 3] }) }
fn local() -> T { let r: R = Ok(W { s: String::from("abc"), d: D(7), b: [1; 3] }); let y = r.unwrap(); y }
fn map(r: R) -> Option<u8> { r.map(|x| x.d.0).ok() }
fn iflet(r: R) -> Option<T> { if let Ok(x) = r { Some(x) } else { None } }
fn letelse(r: R) -> Option<T> { let Ok(x) = r else { return None }; Some(x) }
fn field(s: S) -> Option<T> { s.r.ok() }
fn uerr(r: Result<E, T>) -> T { r.unwrap_err() }
fn swap(r: R) -> Result<E, T> { match r { Ok(x) => Err(x), Err(e) => Ok(e) } }
fn and(r: R) -> R { r.and(Ok(W { s: String::from("abc"), d: D(7), b: [1; 3] })) }
fn orr(r: R) -> R { r.or(Ok(W { s: String::from("abc"), d: D(7), b: [1; 3] })) }
fn oror(r: R) -> Option<T> { let o = Some(r); o?.ok() }
pub fn go() { let s = |x: T| println!("= {}", x.d.0); s(unwrap(Ok(W { s: String::from("abc"), d: D(7), b: [1; 3] }))); s(expect(Ok(W { s: String::from("abc"), d: D(7), b: [1; 3] }))); s(or(Ok(W { s: String::from("abc"), d: D(7), b: [1; 3] }))); s(or(Err(vec![D(1), D(2)]))); s(local()); s(uerr(Err(W { s: String::from("abc"), d: D(7), b: [1; 3] }))); if let Ok(x) = ask(Ok(W { s: String::from("abc"), d: D(7), b: [1; 3] })) { s(x) } if let Ok(x) = conv(Ok(W { s: String::from("abc"), d: D(7), b: [1; 3] })) { s(x) } if let Some(x) = ok(Ok(W { s: String::from("abc"), d: D(7), b: [1; 3] })) { s(x) } println!("{}", err(Ok(W { s: String::from("abc"), d: D(7), b: [1; 3] })).is_some()); println!("{:?}", map(Ok(W { s: String::from("abc"), d: D(7), b: [1; 3] }))); if let Some(x) = iflet(Ok(W { s: String::from("abc"), d: D(7), b: [1; 3] })) { s(x) } if let Some(x) = letelse(Ok(W { s: String::from("abc"), d: D(7), b: [1; 3] })) { s(x) } if let Some(x) = field(S { n: 1, r: Ok(W { s: String::from("abc"), d: D(7), b: [1; 3] }) }) { s(x) } if let Err(x) = swap(Ok(W { s: String::from("abc"), d: D(7), b: [1; 3] })) { s(x) } if let Ok(x) = and(Ok(W { s: String::from("abc"), d: D(7), b: [1; 3] })) { s(x) } if let Ok(x) = orr(Ok(W { s: String::from("abc"), d: D(7), b: [1; 3] })) { s(x) } if let Some(x) = oror(Ok(W { s: String::from("abc"), d: D(7), b: [1; 3] })) { s(x) } if let Ok(x) = ask(Err(vec![D(1), D(2)])) { s(x) } if let Ok(x) = conv(Err(vec![D(1), D(2)])) { s(x) } if let Some(x) = ok(Err(vec![D(1), D(2)])) { s(x) } println!("{}", err(Err(vec![D(1), D(2)])).is_some()); println!("{:?}", map(Err(vec![D(1), D(2)]))); if let Some(x) = iflet(Err(vec![D(1), D(2)])) { s(x) } if let Some(x) = letelse(Err(vec![D(1), D(2)])) { s(x) } if let Some(x) = field(S { n: 1, r: Err(vec![D(1), D(2)]) }) { s(x) } if let Err(x) = swap(Err(vec![D(1), D(2)])) { s(x) } if let Ok(x) = and(Err(vec![D(1), D(2)])) { s(x) } if let Ok(x) = orr(Err(vec![D(1), D(2)])) { s(x) } if let Some(x) = oror(Err(vec![D(1), D(2)])) { s(x) }  } }
mod wbx { use super::*; pub type T = W; pub type E = Box<D>; pub type R = Result<T, E>; pub struct S { n: u8, r: R } pub enum F { G(E), N(u8) } impl From<E> for F { fn from(e: E) -> F { F::G(e) } }
fn unwrap(r: R) -> T { r.unwrap() }
fn expect(r: R) -> T { r.expect("e") }
fn ask(r: R) -> R { let x = r?; println!("got {}", x.d.0); Ok(x) }
fn conv(r: R) -> Result<T, F> { let x = r?; Ok(x) }
fn ok(r: R) -> Option<T> { r.ok() }
fn err(r: R) -> Option<E> { r.err() }
fn or(r: R) -> T { r.unwrap_or(W { s: String::from("abc"), d: D(7), b: [1; 3] }) }
fn local() -> T { let r: R = Ok(W { s: String::from("abc"), d: D(7), b: [1; 3] }); let y = r.unwrap(); y }
fn map(r: R) -> Option<u8> { r.map(|x| x.d.0).ok() }
fn iflet(r: R) -> Option<T> { if let Ok(x) = r { Some(x) } else { None } }
fn letelse(r: R) -> Option<T> { let Ok(x) = r else { return None }; Some(x) }
fn field(s: S) -> Option<T> { s.r.ok() }
fn uerr(r: Result<E, T>) -> T { r.unwrap_err() }
fn swap(r: R) -> Result<E, T> { match r { Ok(x) => Err(x), Err(e) => Ok(e) } }
fn and(r: R) -> R { r.and(Ok(W { s: String::from("abc"), d: D(7), b: [1; 3] })) }
fn orr(r: R) -> R { r.or(Ok(W { s: String::from("abc"), d: D(7), b: [1; 3] })) }
fn oror(r: R) -> Option<T> { let o = Some(r); o?.ok() }
pub fn go() { let s = |x: T| println!("= {}", x.d.0); s(unwrap(Ok(W { s: String::from("abc"), d: D(7), b: [1; 3] }))); s(expect(Ok(W { s: String::from("abc"), d: D(7), b: [1; 3] }))); s(or(Ok(W { s: String::from("abc"), d: D(7), b: [1; 3] }))); s(or(Err(Box::new(D(9))))); s(local()); s(uerr(Err(W { s: String::from("abc"), d: D(7), b: [1; 3] }))); if let Ok(x) = ask(Ok(W { s: String::from("abc"), d: D(7), b: [1; 3] })) { s(x) } if let Ok(x) = conv(Ok(W { s: String::from("abc"), d: D(7), b: [1; 3] })) { s(x) } if let Some(x) = ok(Ok(W { s: String::from("abc"), d: D(7), b: [1; 3] })) { s(x) } println!("{}", err(Ok(W { s: String::from("abc"), d: D(7), b: [1; 3] })).is_some()); println!("{:?}", map(Ok(W { s: String::from("abc"), d: D(7), b: [1; 3] }))); if let Some(x) = iflet(Ok(W { s: String::from("abc"), d: D(7), b: [1; 3] })) { s(x) } if let Some(x) = letelse(Ok(W { s: String::from("abc"), d: D(7), b: [1; 3] })) { s(x) } if let Some(x) = field(S { n: 1, r: Ok(W { s: String::from("abc"), d: D(7), b: [1; 3] }) }) { s(x) } if let Err(x) = swap(Ok(W { s: String::from("abc"), d: D(7), b: [1; 3] })) { s(x) } if let Ok(x) = and(Ok(W { s: String::from("abc"), d: D(7), b: [1; 3] })) { s(x) } if let Ok(x) = orr(Ok(W { s: String::from("abc"), d: D(7), b: [1; 3] })) { s(x) } if let Some(x) = oror(Ok(W { s: String::from("abc"), d: D(7), b: [1; 3] })) { s(x) } if let Ok(x) = ask(Err(Box::new(D(9)))) { s(x) } if let Ok(x) = conv(Err(Box::new(D(9)))) { s(x) } if let Some(x) = ok(Err(Box::new(D(9)))) { s(x) } println!("{}", err(Err(Box::new(D(9)))).is_some()); println!("{:?}", map(Err(Box::new(D(9))))); if let Some(x) = iflet(Err(Box::new(D(9)))) { s(x) } if let Some(x) = letelse(Err(Box::new(D(9)))) { s(x) } if let Some(x) = field(S { n: 1, r: Err(Box::new(D(9))) }) { s(x) } if let Err(x) = swap(Err(Box::new(D(9)))) { s(x) } if let Ok(x) = and(Err(Box::new(D(9)))) { s(x) } if let Ok(x) = orr(Err(Box::new(D(9)))) { s(x) } if let Some(x) = oror(Err(Box::new(D(9)))) { s(x) }  } }
mod wrx { use super::*; pub type T = W; pub type E = std::rc::Rc<D>; pub type R = Result<T, E>; pub struct S { n: u8, r: R } pub enum F { G(E), N(u8) } impl From<E> for F { fn from(e: E) -> F { F::G(e) } }
fn unwrap(r: R) -> T { r.unwrap() }
fn expect(r: R) -> T { r.expect("e") }
fn ask(r: R) -> R { let x = r?; println!("got {}", x.d.0); Ok(x) }
fn conv(r: R) -> Result<T, F> { let x = r?; Ok(x) }
fn ok(r: R) -> Option<T> { r.ok() }
fn err(r: R) -> Option<E> { r.err() }
fn or(r: R) -> T { r.unwrap_or(W { s: String::from("abc"), d: D(7), b: [1; 3] }) }
fn local() -> T { let r: R = Ok(W { s: String::from("abc"), d: D(7), b: [1; 3] }); let y = r.unwrap(); y }
fn map(r: R) -> Option<u8> { r.map(|x| x.d.0).ok() }
fn iflet(r: R) -> Option<T> { if let Ok(x) = r { Some(x) } else { None } }
fn letelse(r: R) -> Option<T> { let Ok(x) = r else { return None }; Some(x) }
fn field(s: S) -> Option<T> { s.r.ok() }
fn uerr(r: Result<E, T>) -> T { r.unwrap_err() }
fn swap(r: R) -> Result<E, T> { match r { Ok(x) => Err(x), Err(e) => Ok(e) } }
fn and(r: R) -> R { r.and(Ok(W { s: String::from("abc"), d: D(7), b: [1; 3] })) }
fn orr(r: R) -> R { r.or(Ok(W { s: String::from("abc"), d: D(7), b: [1; 3] })) }
fn oror(r: R) -> Option<T> { let o = Some(r); o?.ok() }
pub fn go() { let s = |x: T| println!("= {}", x.d.0); s(unwrap(Ok(W { s: String::from("abc"), d: D(7), b: [1; 3] }))); s(expect(Ok(W { s: String::from("abc"), d: D(7), b: [1; 3] }))); s(or(Ok(W { s: String::from("abc"), d: D(7), b: [1; 3] }))); s(or(Err(std::rc::Rc::new(D(9))))); s(local()); s(uerr(Err(W { s: String::from("abc"), d: D(7), b: [1; 3] }))); if let Ok(x) = ask(Ok(W { s: String::from("abc"), d: D(7), b: [1; 3] })) { s(x) } if let Ok(x) = conv(Ok(W { s: String::from("abc"), d: D(7), b: [1; 3] })) { s(x) } if let Some(x) = ok(Ok(W { s: String::from("abc"), d: D(7), b: [1; 3] })) { s(x) } println!("{}", err(Ok(W { s: String::from("abc"), d: D(7), b: [1; 3] })).is_some()); println!("{:?}", map(Ok(W { s: String::from("abc"), d: D(7), b: [1; 3] }))); if let Some(x) = iflet(Ok(W { s: String::from("abc"), d: D(7), b: [1; 3] })) { s(x) } if let Some(x) = letelse(Ok(W { s: String::from("abc"), d: D(7), b: [1; 3] })) { s(x) } if let Some(x) = field(S { n: 1, r: Ok(W { s: String::from("abc"), d: D(7), b: [1; 3] }) }) { s(x) } if let Err(x) = swap(Ok(W { s: String::from("abc"), d: D(7), b: [1; 3] })) { s(x) } if let Ok(x) = and(Ok(W { s: String::from("abc"), d: D(7), b: [1; 3] })) { s(x) } if let Ok(x) = orr(Ok(W { s: String::from("abc"), d: D(7), b: [1; 3] })) { s(x) } if let Some(x) = oror(Ok(W { s: String::from("abc"), d: D(7), b: [1; 3] })) { s(x) } if let Ok(x) = ask(Err(std::rc::Rc::new(D(9)))) { s(x) } if let Ok(x) = conv(Err(std::rc::Rc::new(D(9)))) { s(x) } if let Some(x) = ok(Err(std::rc::Rc::new(D(9)))) { s(x) } println!("{}", err(Err(std::rc::Rc::new(D(9)))).is_some()); println!("{:?}", map(Err(std::rc::Rc::new(D(9))))); if let Some(x) = iflet(Err(std::rc::Rc::new(D(9)))) { s(x) } if let Some(x) = letelse(Err(std::rc::Rc::new(D(9)))) { s(x) } if let Some(x) = field(S { n: 1, r: Err(std::rc::Rc::new(D(9))) }) { s(x) } if let Err(x) = swap(Err(std::rc::Rc::new(D(9)))) { s(x) } if let Ok(x) = and(Err(std::rc::Rc::new(D(9)))) { s(x) } if let Ok(x) = orr(Err(std::rc::Rc::new(D(9)))) { s(x) } if let Some(x) = oror(Err(std::rc::Rc::new(D(9)))) { s(x) }  } }
mod wqx { use super::*; pub type T = W; pub type E = (u8, String, u8); pub type R = Result<T, E>; pub struct S { n: u8, r: R } pub enum F { G(E), N(u8) } impl From<E> for F { fn from(e: E) -> F { F::G(e) } }
fn unwrap(r: R) -> T { r.unwrap() }
fn expect(r: R) -> T { r.expect("e") }
fn ask(r: R) -> R { let x = r?; println!("got {}", x.d.0); Ok(x) }
fn conv(r: R) -> Result<T, F> { let x = r?; Ok(x) }
fn ok(r: R) -> Option<T> { r.ok() }
fn err(r: R) -> Option<E> { r.err() }
fn or(r: R) -> T { r.unwrap_or(W { s: String::from("abc"), d: D(7), b: [1; 3] }) }
fn local() -> T { let r: R = Ok(W { s: String::from("abc"), d: D(7), b: [1; 3] }); let y = r.unwrap(); y }
fn map(r: R) -> Option<u8> { r.map(|x| x.d.0).ok() }
fn iflet(r: R) -> Option<T> { if let Ok(x) = r { Some(x) } else { None } }
fn letelse(r: R) -> Option<T> { let Ok(x) = r else { return None }; Some(x) }
fn field(s: S) -> Option<T> { s.r.ok() }
fn uerr(r: Result<E, T>) -> T { r.unwrap_err() }
fn swap(r: R) -> Result<E, T> { match r { Ok(x) => Err(x), Err(e) => Ok(e) } }
fn and(r: R) -> R { r.and(Ok(W { s: String::from("abc"), d: D(7), b: [1; 3] })) }
fn orr(r: R) -> R { r.or(Ok(W { s: String::from("abc"), d: D(7), b: [1; 3] })) }
fn oror(r: R) -> Option<T> { let o = Some(r); o?.ok() }
pub fn go() { let s = |x: T| println!("= {}", x.d.0); s(unwrap(Ok(W { s: String::from("abc"), d: D(7), b: [1; 3] }))); s(expect(Ok(W { s: String::from("abc"), d: D(7), b: [1; 3] }))); s(or(Ok(W { s: String::from("abc"), d: D(7), b: [1; 3] }))); s(or(Err((1, String::from("e"), 2)))); s(local()); s(uerr(Err(W { s: String::from("abc"), d: D(7), b: [1; 3] }))); if let Ok(x) = ask(Ok(W { s: String::from("abc"), d: D(7), b: [1; 3] })) { s(x) } if let Ok(x) = conv(Ok(W { s: String::from("abc"), d: D(7), b: [1; 3] })) { s(x) } if let Some(x) = ok(Ok(W { s: String::from("abc"), d: D(7), b: [1; 3] })) { s(x) } println!("{}", err(Ok(W { s: String::from("abc"), d: D(7), b: [1; 3] })).is_some()); println!("{:?}", map(Ok(W { s: String::from("abc"), d: D(7), b: [1; 3] }))); if let Some(x) = iflet(Ok(W { s: String::from("abc"), d: D(7), b: [1; 3] })) { s(x) } if let Some(x) = letelse(Ok(W { s: String::from("abc"), d: D(7), b: [1; 3] })) { s(x) } if let Some(x) = field(S { n: 1, r: Ok(W { s: String::from("abc"), d: D(7), b: [1; 3] }) }) { s(x) } if let Err(x) = swap(Ok(W { s: String::from("abc"), d: D(7), b: [1; 3] })) { s(x) } if let Ok(x) = and(Ok(W { s: String::from("abc"), d: D(7), b: [1; 3] })) { s(x) } if let Ok(x) = orr(Ok(W { s: String::from("abc"), d: D(7), b: [1; 3] })) { s(x) } if let Some(x) = oror(Ok(W { s: String::from("abc"), d: D(7), b: [1; 3] })) { s(x) } if let Ok(x) = ask(Err((1, String::from("e"), 2))) { s(x) } if let Ok(x) = conv(Err((1, String::from("e"), 2))) { s(x) } if let Some(x) = ok(Err((1, String::from("e"), 2))) { s(x) } println!("{}", err(Err((1, String::from("e"), 2))).is_some()); println!("{:?}", map(Err((1, String::from("e"), 2)))); if let Some(x) = iflet(Err((1, String::from("e"), 2))) { s(x) } if let Some(x) = letelse(Err((1, String::from("e"), 2))) { s(x) } if let Some(x) = field(S { n: 1, r: Err((1, String::from("e"), 2)) }) { s(x) } if let Err(x) = swap(Err((1, String::from("e"), 2))) { s(x) } if let Ok(x) = and(Err((1, String::from("e"), 2))) { s(x) } if let Ok(x) = orr(Err((1, String::from("e"), 2))) { s(x) } if let Some(x) = oror(Err((1, String::from("e"), 2))) { s(x) }  } }
mod wzx { use super::*; pub type T = W; pub type E = Option<String>; pub type R = Result<T, E>; pub struct S { n: u8, r: R } pub enum F { G(E), N(u8) } impl From<E> for F { fn from(e: E) -> F { F::G(e) } }
fn unwrap(r: R) -> T { r.unwrap() }
fn expect(r: R) -> T { r.expect("e") }
fn ask(r: R) -> R { let x = r?; println!("got {}", x.d.0); Ok(x) }
fn conv(r: R) -> Result<T, F> { let x = r?; Ok(x) }
fn ok(r: R) -> Option<T> { r.ok() }
fn err(r: R) -> Option<E> { r.err() }
fn or(r: R) -> T { r.unwrap_or(W { s: String::from("abc"), d: D(7), b: [1; 3] }) }
fn local() -> T { let r: R = Ok(W { s: String::from("abc"), d: D(7), b: [1; 3] }); let y = r.unwrap(); y }
fn map(r: R) -> Option<u8> { r.map(|x| x.d.0).ok() }
fn iflet(r: R) -> Option<T> { if let Ok(x) = r { Some(x) } else { None } }
fn letelse(r: R) -> Option<T> { let Ok(x) = r else { return None }; Some(x) }
fn field(s: S) -> Option<T> { s.r.ok() }
fn uerr(r: Result<E, T>) -> T { r.unwrap_err() }
fn swap(r: R) -> Result<E, T> { match r { Ok(x) => Err(x), Err(e) => Ok(e) } }
fn and(r: R) -> R { r.and(Ok(W { s: String::from("abc"), d: D(7), b: [1; 3] })) }
fn orr(r: R) -> R { r.or(Ok(W { s: String::from("abc"), d: D(7), b: [1; 3] })) }
fn oror(r: R) -> Option<T> { let o = Some(r); o?.ok() }
pub fn go() { let s = |x: T| println!("= {}", x.d.0); s(unwrap(Ok(W { s: String::from("abc"), d: D(7), b: [1; 3] }))); s(expect(Ok(W { s: String::from("abc"), d: D(7), b: [1; 3] }))); s(or(Ok(W { s: String::from("abc"), d: D(7), b: [1; 3] }))); s(or(Err(Some(String::from("e"))))); s(local()); s(uerr(Err(W { s: String::from("abc"), d: D(7), b: [1; 3] }))); if let Ok(x) = ask(Ok(W { s: String::from("abc"), d: D(7), b: [1; 3] })) { s(x) } if let Ok(x) = conv(Ok(W { s: String::from("abc"), d: D(7), b: [1; 3] })) { s(x) } if let Some(x) = ok(Ok(W { s: String::from("abc"), d: D(7), b: [1; 3] })) { s(x) } println!("{}", err(Ok(W { s: String::from("abc"), d: D(7), b: [1; 3] })).is_some()); println!("{:?}", map(Ok(W { s: String::from("abc"), d: D(7), b: [1; 3] }))); if let Some(x) = iflet(Ok(W { s: String::from("abc"), d: D(7), b: [1; 3] })) { s(x) } if let Some(x) = letelse(Ok(W { s: String::from("abc"), d: D(7), b: [1; 3] })) { s(x) } if let Some(x) = field(S { n: 1, r: Ok(W { s: String::from("abc"), d: D(7), b: [1; 3] }) }) { s(x) } if let Err(x) = swap(Ok(W { s: String::from("abc"), d: D(7), b: [1; 3] })) { s(x) } if let Ok(x) = and(Ok(W { s: String::from("abc"), d: D(7), b: [1; 3] })) { s(x) } if let Ok(x) = orr(Ok(W { s: String::from("abc"), d: D(7), b: [1; 3] })) { s(x) } if let Some(x) = oror(Ok(W { s: String::from("abc"), d: D(7), b: [1; 3] })) { s(x) } if let Ok(x) = ask(Err(Some(String::from("e")))) { s(x) } if let Ok(x) = conv(Err(Some(String::from("e")))) { s(x) } if let Some(x) = ok(Err(Some(String::from("e")))) { s(x) } println!("{}", err(Err(Some(String::from("e")))).is_some()); println!("{:?}", map(Err(Some(String::from("e"))))); if let Some(x) = iflet(Err(Some(String::from("e")))) { s(x) } if let Some(x) = letelse(Err(Some(String::from("e")))) { s(x) } if let Some(x) = field(S { n: 1, r: Err(Some(String::from("e"))) }) { s(x) } if let Err(x) = swap(Err(Some(String::from("e")))) { s(x) } if let Ok(x) = and(Err(Some(String::from("e")))) { s(x) } if let Ok(x) = orr(Err(Some(String::from("e")))) { s(x) } if let Some(x) = oror(Err(Some(String::from("e")))) { s(x) }  } }
mod whx { use super::*; pub type T = W; pub type E = H; pub type R = Result<T, E>; pub struct S { n: u8, r: R } pub enum F { G(E), N(u8) } impl From<E> for F { fn from(e: E) -> F { F::G(e) } }
fn unwrap(r: R) -> T { r.unwrap() }
fn expect(r: R) -> T { r.expect("e") }
fn ask(r: R) -> R { let x = r?; println!("got {}", x.d.0); Ok(x) }
fn conv(r: R) -> Result<T, F> { let x = r?; Ok(x) }
fn ok(r: R) -> Option<T> { r.ok() }
fn err(r: R) -> Option<E> { r.err() }
fn or(r: R) -> T { r.unwrap_or(W { s: String::from("abc"), d: D(7), b: [1; 3] }) }
fn local() -> T { let r: R = Ok(W { s: String::from("abc"), d: D(7), b: [1; 3] }); let y = r.unwrap(); y }
fn map(r: R) -> Option<u8> { r.map(|x| x.d.0).ok() }
fn iflet(r: R) -> Option<T> { if let Ok(x) = r { Some(x) } else { None } }
fn letelse(r: R) -> Option<T> { let Ok(x) = r else { return None }; Some(x) }
fn field(s: S) -> Option<T> { s.r.ok() }
fn uerr(r: Result<E, T>) -> T { r.unwrap_err() }
fn swap(r: R) -> Result<E, T> { match r { Ok(x) => Err(x), Err(e) => Ok(e) } }
fn and(r: R) -> R { r.and(Ok(W { s: String::from("abc"), d: D(7), b: [1; 3] })) }
fn orr(r: R) -> R { r.or(Ok(W { s: String::from("abc"), d: D(7), b: [1; 3] })) }
fn oror(r: R) -> Option<T> { let o = Some(r); o?.ok() }
pub fn go() { let s = |x: T| println!("= {}", x.d.0); s(unwrap(Ok(W { s: String::from("abc"), d: D(7), b: [1; 3] }))); s(expect(Ok(W { s: String::from("abc"), d: D(7), b: [1; 3] }))); s(or(Ok(W { s: String::from("abc"), d: D(7), b: [1; 3] }))); s(or(Err(H { a: 1, v: vec![4], s: String::from("h") }))); s(local()); s(uerr(Err(W { s: String::from("abc"), d: D(7), b: [1; 3] }))); if let Ok(x) = ask(Ok(W { s: String::from("abc"), d: D(7), b: [1; 3] })) { s(x) } if let Ok(x) = conv(Ok(W { s: String::from("abc"), d: D(7), b: [1; 3] })) { s(x) } if let Some(x) = ok(Ok(W { s: String::from("abc"), d: D(7), b: [1; 3] })) { s(x) } println!("{}", err(Ok(W { s: String::from("abc"), d: D(7), b: [1; 3] })).is_some()); println!("{:?}", map(Ok(W { s: String::from("abc"), d: D(7), b: [1; 3] }))); if let Some(x) = iflet(Ok(W { s: String::from("abc"), d: D(7), b: [1; 3] })) { s(x) } if let Some(x) = letelse(Ok(W { s: String::from("abc"), d: D(7), b: [1; 3] })) { s(x) } if let Some(x) = field(S { n: 1, r: Ok(W { s: String::from("abc"), d: D(7), b: [1; 3] }) }) { s(x) } if let Err(x) = swap(Ok(W { s: String::from("abc"), d: D(7), b: [1; 3] })) { s(x) } if let Ok(x) = and(Ok(W { s: String::from("abc"), d: D(7), b: [1; 3] })) { s(x) } if let Ok(x) = orr(Ok(W { s: String::from("abc"), d: D(7), b: [1; 3] })) { s(x) } if let Some(x) = oror(Ok(W { s: String::from("abc"), d: D(7), b: [1; 3] })) { s(x) } if let Ok(x) = ask(Err(H { a: 1, v: vec![4], s: String::from("h") })) { s(x) } if let Ok(x) = conv(Err(H { a: 1, v: vec![4], s: String::from("h") })) { s(x) } if let Some(x) = ok(Err(H { a: 1, v: vec![4], s: String::from("h") })) { s(x) } println!("{}", err(Err(H { a: 1, v: vec![4], s: String::from("h") })).is_some()); println!("{:?}", map(Err(H { a: 1, v: vec![4], s: String::from("h") }))); if let Some(x) = iflet(Err(H { a: 1, v: vec![4], s: String::from("h") })) { s(x) } if let Some(x) = letelse(Err(H { a: 1, v: vec![4], s: String::from("h") })) { s(x) } if let Some(x) = field(S { n: 1, r: Err(H { a: 1, v: vec![4], s: String::from("h") }) }) { s(x) } if let Err(x) = swap(Err(H { a: 1, v: vec![4], s: String::from("h") })) { s(x) } if let Ok(x) = and(Err(H { a: 1, v: vec![4], s: String::from("h") })) { s(x) } if let Ok(x) = orr(Err(H { a: 1, v: vec![4], s: String::from("h") })) { s(x) } if let Some(x) = oror(Err(H { a: 1, v: vec![4], s: String::from("h") })) { s(x) }  } }
fn main() { println!("wsx"); wsx::go(); println!("wvx"); wvx::go(); println!("wbx"); wbx::go(); println!("wrx"); wrx::go(); println!("wqx"); wqx::go(); println!("wzx"); wzx::go(); println!("whx"); whx::go(); }
