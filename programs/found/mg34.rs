#![allow(warnings)]
#[derive(Debug)] pub struct D(u8); impl Drop for D { fn drop(&mut self) { println!("d{}", self.0) } }
#[derive(Debug)] pub struct P { n: i32, d: D } #[derive(Debug)] pub struct W { s: String, d: D, b: [u8; 3] } #[derive(Debug)] pub struct H { a: u8, v: Vec<u8>, s: String }
mod asx { use super::*; pub type T = [D; 5]; pub type E = String; pub type R = Result<T, E>; pub struct S { n: u8, r: R } pub enum F { G(E), N(u8) } impl From<E> for F { fn from(e: E) -> F { F::G(e) } }
fn unwrap(r: R) -> T { r.unwrap() }
fn expect(r: R) -> T { r.expect("e") }
fn ask(r: R) -> R { let x = r?; println!("got {}", x[4].0); Ok(x) }
fn conv(r: R) -> Result<T, F> { let x = r?; Ok(x) }
fn ok(r: R) -> Option<T> { r.ok() }
fn err(r: R) -> Option<E> { r.err() }
fn or(r: R) -> T { r.unwrap_or([D(3), D(4), D(5), D(6), D(7)]) }
fn local() -> T { let r: R = Ok([D(3), D(4), D(5), D(6), D(7)]); let y = r.unwrap(); y }
fn map(r: R) -> Option<u8> { r.map(|x| x[4].0).ok() }
fn iflet(r: R) -> Option<T> { if let Ok(x) = r { Some(x) } else { None } }
fn letelse(r: R) -> Option<T> { let Ok(x) = r else { return None }; Some(x) }
fn field(s: S) -> Option<T> { s.r.ok() }
fn uerr(r: Result<E, T>) -> T { r.unwrap_err() }
fn swap(r: R) -> Result<E, T> { match r { Ok(x) => Err(x), Err(e) => Ok(e) } }
fn and(r: R) -> R { r.and(Ok([D(3), D(4), D(5), D(6), D(7)])) }
fn orr(r: R) -> R { r.or(Ok([D(3), D(4), D(5), D(6), D(7)])) }
fn oror(r: R) -> Option<T> { let o = Some(r); o?.ok() }
pub fn go() { let s = |x: T| println!("= {}", x[4].0); s(unwrap(Ok([D(3), D(4), D(5), D(6), D(7)]))); s(expect(Ok([D(3), D(4), D(5), D(6), D(7)]))); s(or(Ok([D(3), D(4), D(5), D(6), D(7)]))); s(or(Err(String::from("err")))); s(local()); s(uerr(Err([D(3), D(4), D(5), D(6), D(7)]))); if let Ok(x) = ask(Ok([D(3), D(4), D(5), D(6), D(7)])) { s(x) } if let Ok(x) = conv(Ok([D(3), D(4), D(5), D(6), D(7)])) { s(x) } if let Some(x) = ok(Ok([D(3), D(4), D(5), D(6), D(7)])) { s(x) } println!("{}", err(Ok([D(3), D(4), D(5), D(6), D(7)])).is_some()); println!("{:?}", map(Ok([D(3), D(4), D(5), D(6), D(7)]))); if let Some(x) = iflet(Ok([D(3), D(4), D(5), D(6), D(7)])) { s(x) } if let Some(x) = letelse(Ok([D(3), D(4), D(5), D(6), D(7)])) { s(x) } if let Some(x) = field(S { n: 1, r: Ok([D(3), D(4), D(5), D(6), D(7)]) }) { s(x) } if let Err(x) = swap(Ok([D(3), D(4), D(5), D(6), D(7)])) { s(x) } if let Ok(x) = and(Ok([D(3), D(4), D(5), D(6), D(7)])) { s(x) } if let Ok(x) = orr(Ok([D(3), D(4), D(5), D(6), D(7)])) { s(x) } if let Some(x) = oror(Ok([D(3), D(4), D(5), D(6), D(7)])) { s(x) } if let Ok(x) = ask(Err(String::from("err"))) { s(x) } if let Ok(x) = conv(Err(String::from("err"))) { s(x) } if let Some(x) = ok(Err(String::from("err"))) { s(x) } println!("{}", err(Err(String::from("err"))).is_some()); println!("{:?}", map(Err(String::from("err")))); if let Some(x) = iflet(Err(String::from("err"))) { s(x) } if let Some(x) = letelse(Err(String::from("err"))) { s(x) } if let Some(x) = field(S { n: 1, r: Err(String::from("err")) }) { s(x) } if let Err(x) = swap(Err(String::from("err"))) { s(x) } if let Ok(x) = and(Err(String::from("err"))) { s(x) } if let Ok(x) = orr(Err(String::from("err"))) { s(x) } if let Some(x) = oror(Err(String::from("err"))) { s(x) }  } }
mod avx { use super::*; pub type T = [D; 5]; pub type E = Vec<D>; pub type R = Result<T, E>; pub struct S { n: u8, r: R } pub enum F { G(E), N(u8) } impl From<E> for F { fn from(e: E) -> F { F::G(e) } }
fn unwrap(r: R) -> T { r.unwrap() }
fn expect(r: R) -> T { r.expect("e") }
fn ask(r: R) -> R { let x = r?; println!("got {}", x[4].0); Ok(x) }
fn conv(r: R) -> Result<T, F> { let x = r?; Ok(x) }
fn ok(r: R) -> Option<T> { r.ok() }
fn err(r: R) -> Option<E> { r.err() }
fn or(r: R) -> T { r.unwrap_or([D(3), D(4), D(5), D(6), D(7)]) }
fn local() -> T { let r: R = Ok([D(3), D(4), D(5), D(6), D(7)]); let y = r.unwrap(); y }
fn map(r: R) -> Option<u8> { r.map(|x| x[4].0).ok() }
fn iflet(r: R) -> Option<T> { if let Ok(x) = r { Some(x) } else { None } }
fn letelse(r: R) -> Option<T> { let Ok(x) = r else { return None }; Some(x) }
fn field(s: S) -> Option<T> { s.r.ok() }
fn uerr(r: Result<E, T>) -> T { r.unwrap_err() }
fn swap(r: R) -> Result<E, T> { match r { Ok(x) => Err(x), Err(e) => Ok(e) } }
fn and(r: R) -> R { r.and(Ok([D(3), D(4), D(5), D(6), D(7)])) }
fn orr(r: R) -> R { r.or(Ok([D(3), D(4), D(5), D(6), D(7)])) }
fn oror(r: R) -> Option<T> { let o = Some(r); o?.ok() }
pub fn go() { let s = |x: T| println!("= {}", x[4].0); s(unwrap(Ok([D(3), D(4), D(5), D(6), D(7)]))); s(expect(Ok([D(3), D(4), D(5), D(6), D(7)]))); s(or(Ok([D(3), D(4), D(5), D(6), D(7)]))); s(or(Err(vec![D(1), D(2)]))); s(local()); s(uerr(Err([D(3), D(4), D(5), D(6), D(7)]))); if let Ok(x) = ask(Ok([D(3), D(4), D(5), D(6), D(7)])) { s(x) } if let Ok(x) = conv(Ok([D(3), D(4), D(5), D(6), D(7)])) { s(x) } if let Some(x) = ok(Ok([D(3), D(4), D(5), D(6), D(7)])) { s(x) } println!("{}", err(Ok([D(3), D(4), D(5), D(6), D(7)])).is_some()); println!("{:?}", map(Ok([D(3), D(4), D(5), D(6), D(7)]))); if let Some(x) = iflet(Ok([D(3), D(4), D(5), D(6), D(7)])) { s(x) } if let Some(x) = letelse(Ok([D(3), D(4), D(5), D(6), D(7)])) { s(x) } if let Some(x) = field(S { n: 1, r: Ok([D(3), D(4), D(5), D(6), D(7)]) }) { s(x) } if let Err(x) = swap(Ok([D(3), D(4), D(5), D(6), D(7)])) { s(x) } if let Ok(x) = and(Ok([D(3), D(4), D(5), D(6), D(7)])) { s(x) } if let Ok(x) = orr(Ok([D(3), D(4), D(5), D(6), D(7)])) { s(x) } if let Some(x) = oror(Ok([D(3), D(4), D(5), D(6), D(7)])) { s(x) } if let Ok(x) = ask(Err(vec![D(1), D(2)])) { s(x) } if let Ok(x) = conv(Err(vec![D(1), D(2)])) { s(x) } if let Some(x) = ok(Err(vec![D(1), D(2)])) { s(x) } println!("{}", err(Err(vec![D(1), D(2)])).is_some()); println!("{:?}", map(Err(vec![D(1), D(2)]))); if let Some(x) = iflet(Err(vec![D(1), D(2)])) { s(x) } if let Some(x) = letelse(Err(vec![D(1), D(2)])) { s(x) } if let Some(x) = field(S { n: 1, r: Err(vec![D(1), D(2)]) }) { s(x) } if let Err(x) = swap(Err(vec![D(1), D(2)])) { s(x) } if let Ok(x) = and(Err(vec![D(1), D(2)])) { s(x) } if let Ok(x) = orr(Err(vec![D(1), D(2)])) { s(x) } if let Some(x) = oror(Err(vec![D(1), D(2)])) { s(x) }  } }
mod abx { use super::*; pub type T = [D; 5]; pub type E = Box<D>; pub type R = Result<T, E>; pub struct S { n: u8, r: R } pub enum F { G(E), N(u8) } impl From<E> for F { fn from(e: E) -> F { F::G(e) } }
fn unwrap(r: R) -> T { r.unwrap() }
fn expect(r: R) -> T { r.expect("e") }
fn ask(r: R) -> R { let x = r?; println!("got {}", x[4].0); Ok(x) }
fn conv(r: R) -> Result<T, F> { let x = r?; Ok(x) }
fn ok(r: R) -> Option<T> { r.ok() }
fn err(r: R) -> Option<E> { r.err() }
fn or(r: R) -> T { r.unwrap_or([D(3), D(4), D(5), D(6), D(7)]) }
fn local() -> T { let r: R = Ok([D(3), D(4), D(5), D(6), D(7)]); let y = r.unwrap(); y }
fn map(r: R) -> Option<u8> { r.map(|x| x[4].0).ok() }
fn iflet(r: R) -> Option<T> { if let Ok(x) = r { Some(x) } else { None } }
fn letelse(r: R) -> Option<T> { let Ok(x) = r else { return None }; Some(x) }
fn field(s: S) -> Option<T> { s.r.ok() }
fn uerr(r: Result<E, T>) -> T { r.unwrap_err() }
fn swap(r: R) -> Result<E, T> { match r { Ok(x) => Err(x), Err(e) => Ok(e) } }
fn and(r: R) -> R { r.and(Ok([D(3), D(4), D(5), D(6), D(7)])) }
fn orr(r: R) -> R { r.or(Ok([D(3), D(4), D(5), D(6), D(7)])) }
fn oror(r: R) -> Option<T> { let o = Some(r); o?.ok() }
pub fn go() { let s = |x: T| println!("= {}", x[4].0); s(unwrap(Ok([D(3), D(4), D(5), D(6), D(7)]))); s(expect(Ok([D(3), D(4), D(5), D(6), D(7)]))); s(or(Ok([D(3), D(4), D(5), D(6), D(7)]))); s(or(Err(Box::new(D(9))))); s(local()); s(uerr(Err([D(3), D(4), D(5), D(6), D(7)]))); if let Ok(x) = ask(Ok([D(3), D(4), D(5), D(6), D(7)])) { s(x) } if let Ok(x) = conv(Ok([D(3), D(4), D(5), D(6), D(7)])) { s(x) } if let Some(x) = ok(Ok([D(3), D(4), D(5), D(6), D(7)])) { s(x) } println!("{}", err(Ok([D(3), D(4), D(5), D(6), D(7)])).is_some()); println!("{:?}", map(Ok([D(3), D(4), D(5), D(6), D(7)]))); if let Some(x) = iflet(Ok([D(3), D(4), D(5), D(6), D(7)])) { s(x) } if let Some(x) = letelse(Ok([D(3), D(4), D(5), D(6), D(7)])) { s(x) } if let Some(x) = field(S { n: 1, r: Ok([D(3), D(4), D(5), D(6), D(7)]) }) { s(x) } if let Err(x) = swap(Ok([D(3), D(4), D(5), D(6), D(7)])) { s(x) } if let Ok(x) = and(Ok([D(3), D(4), D(5), D(6), D(7)])) { s(x) } if let Ok(x) = orr(Ok([D(3), D(4), D(5), D(6), D(7)])) { s(x) } if let Some(x) = oror(Ok([D(3), D(4), D(5), D(6), D(7)])) { s(x) } if let Ok(x) = ask(Err(Box::new(D(9)))) { s(x) } if let Ok(x) = conv(Err(Box::new(D(9)))) { s(x) } if let Some(x) = ok(Err(Box::new(D(9)))) { s(x) } println!("{}", err(Err(Box::new(D(9)))).is_some()); println!("{:?}", map(Err(Box::new(D(9))))); if let Some(x) = iflet(Err(Box::new(D(9)))) { s(x) } if let Some(x) = letelse(Err(Box::new(D(9)))) { s(x) } if let Some(x) = field(S { n: 1, r: Err(Box::new(D(9))) }) { s(x) } if let Err(x) = swap(Err(Box::new(D(9)))) { s(x) } if let Ok(x) = and(Err(Box::new(D(9)))) { s(x) } if let Ok(x) = orr(Err(Box::new(D(9)))) { s(x) } if let Some(x) = oror(Err(Box::new(D(9)))) { s(x) }  } }
mod arx { use super::*; pub type T = [D; 5]; pub type E = std::rc::Rc<D>; pub type R = Result<T, E>; pub struct S { n: u8, r: R } pub enum F { G(E), N(u8) } impl From<E> for F { fn from(e: E) -> F { F::G(e) } }
fn unwrap(r: R) -> T { r.unwrap() }
fn expect(r: R) -> T { r.expect("e") }
fn ask(r: R) -> R { let x = r?; println!("got {}", x[4].0); Ok(x) }
fn conv(r: R) -> Result<T, F> { let x = r?; Ok(x) }
fn ok(r: R) -> Option<T> { r.ok() }
fn err(r: R) -> Option<E> { r.err() }
fn or(r: R) -> T { r.unwrap_or([D(3), D(4), D(5), D(6), D(7)]) }
fn local() -> T { let r: R = Ok([D(3), D(4), D(5), D(6), D(7)]); let y = r.unwrap(); y }
fn map(r: R) -> Option<u8> { r.map(|x| x[4].0).ok() }
fn iflet(r: R) -> Option<T> { if let Ok(x) = r { Some(x) } else { None } }
fn letelse(r: R) -> Option<T> { let Ok(x) = r else { return None }; Some(x) }
fn field(s: S) -> Option<T> { s.r.ok() }
fn uerr(r: Result<E, T>) -> T { r.unwrap_err() }
fn swap(r: R) -> Result<E, T> { match r { Ok(x) => Err(x), Err(e) => Ok(e) } }
fn and(r: R) -> R { r.and(Ok([D(3), D(4), D(5), D(6), D(7)])) }
fn orr(r: R) -> R { r.or(Ok([D(3), D(4), D(5), D(6), D(7)])) }
fn oror(r: R) -> Option<T> { let o = Some(r); o?.ok() }
pub fn go() { let s = |x: T| println!("= {}", x[4].0); s(unwrap(Ok([D(3), D(4), D(5), D(6), D(7)]))); s(expect(Ok([D(3), D(4), D(5), D(6), D(7)]))); s(or(Ok([D(3), D(4), D(5), D(6), D(7)]))); s(or(Err(std::rc::Rc::new(D(9))))); s(local()); s(uerr(Err([D(3), D(4), D(5), D(6), D(7)]))); if let Ok(x) = ask(Ok([D(3), D(4), D(5), D(6), D(7)])) { s(x) } if let Ok(x) = conv(Ok([D(3), D(4), D(5), D(6), D(7)])) { s(x) } if let Some(x) = ok(Ok([D(3), D(4), D(5), D(6), D(7)])) { s(x) } println!("{}", err(Ok([D(3), D(4), D(5), D(6), D(7)])).is_some()); println!("{:?}", map(Ok([D(3), D(4), D(5), D(6), D(7)]))); if let Some(x) = iflet(Ok([D(3), D(4), D(5), D(6), D(7)])) { s(x) } if let Some(x) = letelse(Ok([D(3), D(4), D(5), D(6), D(7)])) { s(x) } if let Some(x) = field(S { n: 1, r: Ok([D(3), D(4), D(5), D(6), D(7)]) }) { s(x) } if let Err(x) = swap(Ok([D(3), D(4), D(5), D(6), D(7)])) { s(x) } if let Ok(x) = and(Ok([D(3), D(4), D(5), D(6), D(7)])) { s(x) } if let Ok(x) = orr(Ok([D(3), D(4), D(5), D(6), D(7)])) { s(x) } if let Some(x) = oror(Ok([D(3), D(4), D(5), D(6), D(7)])) { s(x) } if let Ok(x) = ask(Err(std::rc::Rc::new(D(9)))) { s(x) } if let Ok(x) = conv(Err(std::rc::Rc::new(D(9)))) { s(x) } if let Some(x) = ok(Err(std::rc::Rc::new(D(9)))) { s(x) } println!("{}", err(Err(std::rc::Rc::new(D(9)))).is_some()); println!("{:?}", map(Err(std::rc::Rc::new(D(9))))); if let Some(x) = iflet(Err(std::rc::Rc::new(D(9)))) { s(x) } if let Some(x) = letelse(Err(std::rc::Rc::new(D(9)))) { s(x) } if let Some(x) = field(S { n: 1, r: Err(std::rc::Rc::new(D(9))) }) { s(x) } if let Err(x) = swap(Err(std::rc::Rc::new(D(9)))) { s(x) } if let Ok(x) = and(Err(std::rc::Rc::new(D(9)))) { s(x) } if let Ok(x) = orr(Err(std::rc::Rc::new(D(9)))) { s(x) } if let Some(x) = oror(Err(std::rc::Rc::new(D(9)))) { s(x) }  } }
mod aqx { use super::*; pub type T = [D; 5]; pub type E = (u8, String, u8); pub type R = Result<T, E>; pub struct S { n: u8, r: R } pub enum F { G(E), N(u8) } impl From<E> for F { fn from(e: E) -> F { F::G(e) } }
fn unwrap(r: R) -> T { r.unwrap() }
fn expect(r: R) -> T { r.expect("e") }
fn ask(r: R) -> R { let x = r?; println!("got {}", x[4].0); Ok(x) }
fn conv(r: R) -> Result<T, F> { let x = r?; Ok(x) }
fn ok(r: R) -> Option<T> { r.ok() }
fn err(r: R) -> Option<E> { r.err() }
fn or(r: R) -> T { r.unwrap_or([D(3), D(4), D(5), D(6), D(7)]) }
fn local() -> T { let r: R = Ok([D(3), D(4), D(5), D(6), D(7)]); let y = r.unwrap(); y }
fn map(r: R) -> Option<u8> { r.map(|x| x[4].0).ok() }
fn iflet(r: R) -> Option<T> { if let Ok(x) = r { Some(x) } else { None } }
fn letelse(r: R) -> Option<T> { let Ok(x) = r else { return None }; Some(x) }
fn field(s: S) -> Option<T> { s.r.ok() }
fn uerr(r: Result<E, T>) -> T { r.unwrap_err() }
fn swap(r: R) -> Result<E, T> { match r { Ok(x) => Err(x), Err(e) => Ok(e) } }
fn and(r: R) -> R { r.and(Ok([D(3), D(4), D(5), D(6), D(7)])) }
fn orr(r: R) -> R { r.or(Ok([D(3), D(4), D(5), D(6), D(7)])) }
fn oror(r: R) -> Option<T> { let o = Some(r); o?.ok() }
pub fn go() { let s = |x: T| println!("= {}", x[4].0); s(unwrap(Ok([D(3), D(4), D(5), D(6), D(7)]))); s(expect(Ok([D(3), D(4), D(5), D(6), D(7)]))); s(or(Ok([D(3), D(4), D(5), D(6), D(7)]))); s(or(Err((1, String::from("e"), 2)))); s(local()); s(uerr(Err([D(3), D(4), D(5), D(6), D(7)]))); if let Ok(x) = ask(Ok([D(3), D(4), D(5), D(6), D(7)])) { s(x) } if let Ok(x) = conv(Ok([D(3), D(4), D(5), D(6), D(7)])) { s(x) } if let Some(x) = ok(Ok([D(3), D(4), D(5), D(6), D(7)])) { s(x) } println!("{}", err(Ok([D(3), D(4), D(5), D(6), D(7)])).is_some()); println!("{:?}", map(Ok([D(3), D(4), D(5), D(6), D(7)]))); if let Some(x) = iflet(Ok([D(3), D(4), D(5), D(6), D(7)])) { s(x) } if let Some(x) = letelse(Ok([D(3), D(4), D(5), D(6), D(7)])) { s(x) } if let Some(x) = field(S { n: 1, r: Ok([D(3), D(4), D(5), D(6), D(7)]) }) { s(x) } if let Err(x) = swap(Ok([D(3), D(4), D(5), D(6), D(7)])) { s(x) } if let Ok(x) = and(Ok([D(3), D(4), D(5), D(6), D(7)])) { s(x) } if let Ok(x) = orr(Ok([D(3), D(4), D(5), D(6), D(7)])) { s(x) } if let Some(x) = oror(Ok([D(3), D(4), D(5), D(6), D(7)])) { s(x) } if let Ok(x) = ask(Err((1, String::from("e"), 2))) { s(x) } if let Ok(x) = conv(Err((1, String::from("e"), 2))) { s(x) } if let Some(x) = ok(Err((1, String::from("e"), 2))) { s(x) } println!("{}", err(Err((1, String::from("e"), 2))).is_some()); println!("{:?}", map(Err((1, String::from("e"), 2)))); if let Some(x) = iflet(Err((1, String::from("e"), 2))) { s(x) } if let Some(x) = letelse(Err((1, String::from("e"), 2))) { s(x) } if let Some(x) = field(S { n: 1, r: Err((1, String::from("e"), 2)) }) { s(x) } if let Err(x) = swap(Err((1, String::from("e"), 2))) { s(x) } if let Ok(x) = and(Err((1, String::from("e"), 2))) { s(x) } if let Ok(x) = orr(Err((1, String::from("e"), 2))) { s(x) } if let Some(x) = oror(Err((1, String::from("e"), 2))) { s(x) }  } }
mod azx { use super::*; pub type T = [D; 5]; pub type E = Option<String>; pub type R = Result<T, E>; pub struct S { n: u8, r: R } pub enum F { G(E), N(u8) } impl From<E> for F { fn from(e: E) -> F { F::G(e) } }
fn unwrap(r: R) -> T { r.unwrap() }
fn expect(r: R) -> T { r.expect("e") }
fn ask(r: R) -> R { let x = r?; println!("got {}", x[4].0); Ok(x) }
fn conv(r: R) -> Result<T, F> { let x = r?; Ok(x) }
fn ok(r: R) -> Option<T> { r.ok() }
fn err(r: R) -> Option<E> { r.err() }
fn or(r: R) -> T { r.unwrap_or([D(3), D(4), D(5), D(6), D(7)]) }
fn local() -> T { let r: R = Ok([D(3), D(4), D(5), D(6), D(7)]); let y = r.unwrap(); y }
fn map(r: R) -> Option<u8> { r.map(|x| x[4].0).ok() }
fn iflet(r: R) -> Option<T> { if let Ok(x) = r { Some(x) } else { None } }
fn letelse(r: R) -> Option<T> { let Ok(x) = r else { return None }; Some(x) }
fn field(s: S) -> Option<T> { s.r.ok() }
fn uerr(r: Result<E, T>) -> T { r.unwrap_err() }
fn swap(r: R) -> Result<E, T> { match r { Ok(x) => Err(x), Err(e) => Ok(e) } }
fn and(r: R) -> R { r.and(Ok([D(3), D(4), D(5), D(6), D(7)])) }
fn orr(r: R) -> R { r.or(Ok([D(3), D(4), D(5), D(6), D(7)])) }
fn oror(r: R) -> Option<T> { let o = Some(r); o?.ok() }
pub fn go() { let s = |x: T| println!("= {}", x[4].0); s(unwrap(Ok([D(3), D(4), D(5), D(6), D(7)]))); s(expect(Ok([D(3), D(4), D(5), D(6), D(7)]))); s(or(Ok([D(3), D(4), D(5), D(6), D(7)]))); s(or(Err(Some(String::from("e"))))); s(local()); s(uerr(Err([D(3), D(4), D(5), D(6), D(7)]))); if let Ok(x) = ask(Ok([D(3), D(4), D(5), D(6), D(7)])) { s(x) } if let Ok(x) = conv(Ok([D(3), D(4), D(5), D(6), D(7)])) { s(x) } if let Some(x) = ok(Ok([D(3), D(4), D(5), D(6), D(7)])) { s(x) } println!("{}", err(Ok([D(3), D(4), D(5), D(6), D(7)])).is_some()); println!("{:?}", map(Ok([D(3), D(4), D(5), D(6), D(7)]))); if let Some(x) = iflet(Ok([D(3), D(4), D(5), D(6), D(7)])) { s(x) } if let Some(x) = letelse(Ok([D(3), D(4), D(5), D(6), D(7)])) { s(x) } if let Some(x) = field(S { n: 1, r: Ok([D(3), D(4), D(5), D(6), D(7)]) }) { s(x) } if let Err(x) = swap(Ok([D(3), D(4), D(5), D(6), D(7)])) { s(x) } if let Ok(x) = and(Ok([D(3), D(4), D(5), D(6), D(7)])) { s(x) } if let Ok(x) = orr(Ok([D(3), D(4), D(5), D(6), D(7)])) { s(x) } if let Some(x) = oror(Ok([D(3), D(4), D(5), D(6), D(7)])) { s(x) } if let Ok(x) = ask(Err(Some(String::from("e")))) { s(x) } if let Ok(x) = conv(Err(Some(String::from("e")))) { s(x) } if let Some(x) = ok(Err(Some(String::from("e")))) { s(x) } println!("{}", err(Err(Some(String::from("e")))).is_some()); println!("{:?}", map(Err(Some(String::from("e"))))); if let Some(x) = iflet(Err(Some(String::from("e")))) { s(x) } if let Some(x) = letelse(Err(Some(String::from("e")))) { s(x) } if let Some(x) = field(S { n: 1, r: Err(Some(String::from("e"))) }) { s(x) } if let Err(x) = swap(Err(Some(String::from("e")))) { s(x) } if let Ok(x) = and(Err(Some(String::from("e")))) { s(x) } if let Ok(x) = orr(Err(Some(String::from("e")))) { s(x) } if let Some(x) = oror(Err(Some(String::from("e")))) { s(x) }  } }
mod ahx { use super::*; pub type T = [D; 5]; pub type E = H; pub type R = Result<T, E>; pub struct S { n: u8, r: R } pub enum F { G(E), N(u8) } impl From<E> for F { fn from(e: E) -> F { F::G(e) } }
fn unwrap(r: R) -> T { r.unwrap() }
fn expect(r: R) -> T { r.expect("e") }
fn ask(r: R) -> R { let x = r?; println!("got {}", x[4].0); Ok(x) }
fn conv(r: R) -> Result<T, F> { let x = r?; Ok(x) }
fn ok(r: R) -> Option<T> { r.ok() }
fn err(r: R) -> Option<E> { r.err() }
fn or(r: R) -> T { r.unwrap_or([D(3), D(4), D(5), D(6), D(7)]) }
fn local() -> T { let r: R = Ok([D(3), D(4), D(5), D(6), D(7)]); let y = r.unwrap(); y }
fn map(r: R) -> Option<u8> { r.map(|x| x[4].0).ok() }
fn iflet(r: R) -> Option<T> { if let Ok(x) = r { Some(x) } else { None } }
fn letelse(r: R) -> Option<T> { let Ok(x) = r else { return None }; Some(x) }
fn field(s: S) -> Option<T> { s.r.ok() }
fn uerr(r: Result<E, T>) -> T { r.unwrap_err() }
fn swap(r: R) -> Result<E, T> { match r { Ok(x) => Err(x), Err(e) => Ok(e) } }
fn and(r: R) -> R { r.and(Ok([D(3), D(4), D(5), D(6), D(7)])) }
fn orr(r: R) -> R { r.or(Ok([D(3), D(4), D(5), D(6), D(7)])) }
fn oror(r: R) -> Option<T> { let o = Some(r); o?.ok() }
pub fn go() { let s = |x: T| println!("= {}", x[4].0); s(unwrap(Ok([D(3), D(4), D(5), D(6), D(7)]))); s(expect(Ok([D(3), D(4), D(5), D(6), D(7)]))); s(or(Ok([D(3), D(4), D(5), D(6), D(7)]))); s(or(Err(H { a: 1, v: vec![4], s: String::from("h") }))); s(local()); s(uerr(Err([D(3), D(4), D(5), D(6), D(7)]))); if let Ok(x) = ask(Ok([D(3), D(4), D(5), D(6), D(7)])) { s(x) } if let Ok(x) = conv(Ok([D(3), D(4), D(5), D(6), D(7)])) { s(x) } if let Some(x) = ok(Ok([D(3), D(4), D(5), D(6), D(7)])) { s(x) } println!("{}", err(Ok([D(3), D(4), D(5), D(6), D(7)])).is_some()); println!("{:?}", map(Ok([D(3), D(4), D(5), D(6), D(7)]))); if let Some(x) = iflet(Ok([D(3), D(4), D(5), D(6), D(7)])) { s(x) } if let Some(x) = letelse(Ok([D(3), D(4), D(5), D(6), D(7)])) { s(x) } if let Some(x) = field(S { n: 1, r: Ok([D(3), D(4), D(5), D(6), D(7)]) }) { s(x) } if let Err(x) = swap(Ok([D(3), D(4), D(5), D(6), D(7)])) { s(x) } if let Ok(x) = and(Ok([D(3), D(4), D(5), D(6), D(7)])) { s(x) } if let Ok(x) = orr(Ok([D(3), D(4), D(5), D(6), D(7)])) { s(x) } if let Some(x) = oror(Ok([D(3), D(4), D(5), D(6), D(7)])) { s(x) } if let Ok(x) = ask(Err(H { a: 1, v: vec![4], s: String::from("h") })) { s(x) } if let Ok(x) = conv(Err(H { a: 1, v: vec![4], s: String::from("h") })) { s(x) } if let Some(x) = ok(Err(H { a: 1, v: vec![4], s: String::from("h") })) { s(x) } println!("{}", err(Err(H { a: 1, v: vec![4], s: String::from("h") })).is_some()); println!("{:?}", map(Err(H { a: 1, v: vec![4], s: String::from("h") }))); if let Some(x) = iflet(Err(H { a: 1, v: vec![4], s: String::from("h") })) { s(x) } if let Some(x) = letelse(Err(H { a: 1, v: vec![4], s: String::from("h") })) { s(x) } if let Some(x) = field(S { n: 1, r: Err(H { a: 1, v: vec![4], s: String::from("h") }) }) { s(x) } if let Err(x) = swap(Err(H { a: 1, v: vec![4], s: String::from("h") })) { s(x) } if let Ok(x) = and(Err(H { a: 1, v: vec![4], s: String::from("h") })) { s(x) } if let Ok(x) = orr(Err(H { a: 1, v: vec![4], s: String::from("h") })) { s(x) } if let Some(x) = oror(Err(H { a: 1, v: vec![4], s: String::from("h") })) { s(x) }  } }
fn main() { println!("asx"); asx::go(); println!("avx"); avx::go(); println!("abx"); abx::go(); println!("arx"); arx::go(); println!("aqx"); aqx::go(); println!("azx"); azx::go(); println!("ahx"); ahx::go(); }
