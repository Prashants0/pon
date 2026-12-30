#![allow(warnings)]
#[derive(Debug)] pub struct D(u8); impl Drop for D { fn drop(&mut self) { println!("d{}", self.0) } }
#[derive(Debug)] pub struct P { n: i32, d: D } #[derive(Debug)] pub struct W { s: String, d: D, b: [u8; 3] }
mod tx { use super::*; pub type T = (D, i32); pub type O = Option<T>;
fn unwrap(r: O) -> T { r.unwrap() }
fn ask(r: O) -> O { let x = r?; println!("got {}", x.0.0); Some(x) }
fn okor(r: O) -> Result<T, String> { r.ok_or(String::from("no")) }
fn okor2(r: O) -> Result<T, W> { r.ok_or(W { s: String::from("w"), d: D(1), b: [0; 3] }) }
fn okelse(r: O) -> Result<T, D> { r.ok_or_else(|| D(1)) }
fn or(r: O) -> T { r.unwrap_or((D(7), 1)) }
fn xor(r: O) -> O { r.xor(None) }
fn xor2(r: O) -> O { r.xor(Some((D(7), 1))) }
fn zip(r: O) -> Option<(T, D)> { r.zip(Some(D(1))) }
fn filter(r: O, b: bool) -> O { r.filter(|x| b) }
fn take(mut r: O) -> O { let t = r.take(); println!("{}", r.is_some()); t }
fn rep(mut r: O) -> O { let t = r.replace((D(7), 1)); println!("{}", r.is_some()); t }
fn ins(mut r: O) -> O { let t = r.insert((D(7), 1)); r }
fn goi(mut r: O) -> O { let t = r.get_or_insert_with(|| (D(7), 1)); r }
fn andt(r: O) -> Option<D> { r.and_then(|x| Some(D(2))) }
fn nest(r: Option<O>) -> O { r? }
fn flat(r: Option<O>) -> O { r.flatten() }
fn trans(r: Result<O, String>) -> Option<Result<T, String>> { r.transpose() }
fn whl(r: O) -> O { let mut r = r; let mut q = None; while let Some(x) = r.take() { q = Some(x) } q }
fn pan(r: O) -> u8 { let x = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| { let y = r.unwrap(); if true { panic!("p") } y })); x.is_ok() as u8 }
fn both(r: O, q: O) -> Option<(T, T)> { Some((r?, q?)) }
pub fn go() { let s = |x: T| println!("= {}", x.0.0); let t = |x: O| if let Some(x) = x { s(x) } else { println!("none") }; s(unwrap(Some((D(7), 1)))); s(or(Some((D(7), 1)))); s(or(None));
for i in 0..2 { let m = || if i == 0 { Some((D(7), 1)) } else { None }; t(ask(m())); if let Ok(x) = okor(m()) { s(x) } if let Ok(x) = okor2(m()) { s(x) } if let Ok(x) = okelse(m()) { s(x) } t(xor(m())); t(xor2(m())); if let Some((x, _)) = zip(m()) { s(x) } t(filter(m(), true)); t(filter(m(), false)); t(take(m())); t(rep(m())); t(ins(m())); t(goi(m())); println!("{}", andt(m()).is_some()); t(nest(Some(m()))); t(flat(Some(m()))); if let Some(Ok(x)) = trans(Ok(m())) { s(x) } t(whl(m())); println!("{}", pan(m())); println!("{}", both(Some((D(7), 1)), m()).is_some()); println!("{}", both(m(), Some((D(7), 1))).is_some()); } } }
mod ux { use super::*; pub type T = (D, u64); pub type O = Option<T>;
fn unwrap(r: O) -> T { r.unwrap() }
fn ask(r: O) -> O { let x = r?; println!("got {}", x.0.0); Some(x) }
fn okor(r: O) -> Result<T, String> { r.ok_or(String::from("no")) }
fn okor2(r: O) -> Result<T, W> { r.ok_or(W { s: String::from("w"), d: D(1), b: [0; 3] }) }
fn okelse(r: O) -> Result<T, D> { r.ok_or_else(|| D(1)) }
fn or(r: O) -> T { r.unwrap_or((D(7), 1)) }
fn xor(r: O) -> O { r.xor(None) }
fn xor2(r: O) -> O { r.xor(Some((D(7), 1))) }
fn zip(r: O) -> Option<(T, D)> { r.zip(Some(D(1))) }
fn filter(r: O, b: bool) -> O { r.filter(|x| b) }
fn take(mut r: O) -> O { let t = r.take(); println!("{}", r.is_some()); t }
fn rep(mut r: O) -> O { let t = r.replace((D(7), 1)); println!("{}", r.is_some()); t }
fn ins(mut r: O) -> O { let t = r.insert((D(7), 1)); r }
fn goi(mut r: O) -> O { let t = r.get_or_insert_with(|| (D(7), 1)); r }
fn andt(r: O) -> Option<D> { r.and_then(|x| Some(D(2))) }
fn nest(r: Option<O>) -> O { r? }
fn flat(r: Option<O>) -> O { r.flatten() }
fn trans(r: Result<O, String>) -> Option<Result<T, String>> { r.transpose() }
fn whl(r: O) -> O { let mut r = r; let mut q = None; while let Some(x) = r.take() { q = Some(x) } q }
fn pan(r: O) -> u8 { let x = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| { let y = r.unwrap(); if true { panic!("p") } y })); x.is_ok() as u8 }
fn both(r: O, q: O) -> Option<(T, T)> { Some((r?, q?)) }
pub fn go() { let s = |x: T| println!("= {}", x.0.0); let t = |x: O| if let Some(x) = x { s(x) } else { println!("none") }; s(unwrap(Some((D(7), 1)))); s(or(Some((D(7), 1)))); s(or(None));
for i in 0..2 { let m = || if i == 0 { Some((D(7), 1)) } else { None }; t(ask(m())); if let Ok(x) = okor(m()) { s(x) } if let Ok(x) = okor2(m()) { s(x) } if let Ok(x) = okelse(m()) { s(x) } t(xor(m())); t(xor2(m())); if let Some((x, _)) = zip(m()) { s(x) } t(filter(m(), true)); t(filter(m(), false)); t(take(m())); t(rep(m())); t(ins(m())); t(goi(m())); println!("{}", andt(m()).is_some()); t(nest(Some(m()))); t(flat(Some(m()))); if let Some(Ok(x)) = trans(Ok(m())) { s(x) } t(whl(m())); println!("{}", pan(m())); println!("{}", both(Some((D(7), 1)), m()).is_some()); println!("{}", both(m(), Some((D(7), 1))).is_some()); } } }
mod px { use super::*; pub type T = P; pub type O = Option<T>;
fn unwrap(r: O) -> T { r.unwrap() }
fn ask(r: O) -> O { let x = r?; println!("got {}", x.d.0); Some(x) }
fn okor(r: O) -> Result<T, String> { r.ok_or(String::from("no")) }
fn okor2(r: O) -> Result<T, W> { r.ok_or(W { s: String::from("w"), d: D(1), b: [0; 3] }) }
fn okelse(r: O) -> Result<T, D> { r.ok_or_else(|| D(1)) }
fn or(r: O) -> T { r.unwrap_or(P { n: 5, d: D(7) }) }
fn xor(r: O) -> O { r.xor(None) }
fn xor2(r: O) -> O { r.xor(Some(P { n: 5, d: D(7) })) }
fn zip(r: O) -> Option<(T, D)> { r.zip(Some(D(1))) }
fn filter(r: O, b: bool) -> O { r.filter(|x| b) }
fn take(mut r: O) -> O { let t = r.take(); println!("{}", r.is_some()); t }
fn rep(mut r: O) -> O { let t = r.replace(P { n: 5, d: D(7) }); println!("{}", r.is_some()); t }
fn ins(mut r: O) -> O { let t = r.insert(P { n: 5, d: D(7) }); r }
fn goi(mut r: O) -> O { let t = r.get_or_insert_with(|| P { n: 5, d: D(7) }); r }
fn andt(r: O) -> Option<D> { r.and_then(|x| Some(D(2))) }
fn nest(r: Option<O>) -> O { r? }
fn flat(r: Option<O>) -> O { r.flatten() }
fn trans(r: Result<O, String>) -> Option<Result<T, String>> { r.transpose() }
fn whl(r: O) -> O { let mut r = r; let mut q = None; while let Some(x) = r.take() { q = Some(x) } q }
fn pan(r: O) -> u8 { let x = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| { let y = r.unwrap(); if true { panic!("p") } y })); x.is_ok() as u8 }
fn both(r: O, q: O) -> Option<(T, T)> { Some((r?, q?)) }
pub fn go() { let s = |x: T| println!("= {}", x.d.0); let t = |x: O| if let Some(x) = x { s(x) } else { println!("none") }; s(unwrap(Some(P { n: 5, d: D(7) }))); s(or(Some(P { n: 5, d: D(7) }))); s(or(None));
for i in 0..2 { let m = || if i == 0 { Some(P { n: 5, d: D(7) }) } else { None }; t(ask(m())); if let Ok(x) = okor(m()) { s(x) } if let Ok(x) = okor2(m()) { s(x) } if let Ok(x) = okelse(m()) { s(x) } t(xor(m())); t(xor2(m())); if let Some((x, _)) = zip(m()) { s(x) } t(filter(m(), true)); t(filter(m(), false)); t(take(m())); t(rep(m())); t(ins(m())); t(goi(m())); println!("{}", andt(m()).is_some()); t(nest(Some(m()))); t(flat(Some(m()))); if let Some(Ok(x)) = trans(Ok(m())) { s(x) } t(whl(m())); println!("{}", pan(m())); println!("{}", both(Some(P { n: 5, d: D(7) }), m()).is_some()); println!("{}", both(m(), Some(P { n: 5, d: D(7) })).is_some()); } } }
mod ax { use super::*; pub type T = [D; 5]; pub type O = Option<T>;
fn unwrap(r: O) -> T { r.unwrap() }
fn ask(r: O) -> O { let x = r?; println!("got {}", x[4].0); Some(x) }
fn okor(r: O) -> Result<T, String> { r.ok_or(String::from("no")) }
fn okor2(r: O) -> Result<T, W> { r.ok_or(W { s: String::from("w"), d: D(1), b: [0; 3] }) }
fn okelse(r: O) -> Result<T, D> { r.ok_or_else(|| D(1)) }
fn or(r: O) -> T { r.unwrap_or([D(3), D(4), D(5), D(6), D(7)]) }
fn xor(r: O) -> O { r.xor(None) }
fn xor2(r: O) -> O { r.xor(Some([D(3), D(4), D(5), D(6), D(7)])) }
fn zip(r: O) -> Option<(T, D)> { r.zip(Some(D(1))) }
fn filter(r: O, b: bool) -> O { r.filter(|x| b) }
fn take(mut r: O) -> O { let t = r.take(); println!("{}", r.is_some()); t }
fn rep(mut r: O) -> O { let t = r.replace([D(3), D(4), D(5), D(6), D(7)]); println!("{}", r.is_some()); t }
fn ins(mut r: O) -> O { let t = r.insert([D(3), D(4), D(5), D(6), D(7)]); r }
fn goi(mut r: O) -> O { let t = r.get_or_insert_with(|| [D(3), D(4), D(5), D(6), D(7)]); r }
fn andt(r: O) -> Option<D> { r.and_then(|x| Some(D(2))) }
fn nest(r: Option<O>) -> O { r? }
fn flat(r: Option<O>) -> O { r.flatten() }
fn trans(r: Result<O, String>) -> Option<Result<T, String>> { r.transpose() }
fn whl(r: O) -> O { let mut r = r; let mut q = None; while let Some(x) = r.take() { q = Some(x) } q }
fn pan(r: O) -> u8 { let x = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| { let y = r.unwrap(); if true { panic!("p") } y })); x.is_ok() as u8 }
fn both(r: O, q: O) -> Option<(T, T)> { Some((r?, q?)) }
pub fn go() { let s = |x: T| println!("= {}", x[4].0); let t = |x: O| if let Some(x) = x { s(x) } else { println!("none") }; s(unwrap(Some([D(3), D(4), D(5), D(6), D(7)]))); s(or(Some([D(3), D(4), D(5), D(6), D(7)]))); s(or(None));
for i in 0..2 { let m = || if i == 0 { Some([D(3), D(4), D(5), D(6), D(7)]) } else { None }; t(ask(m())); if let Ok(x) = okor(m()) { s(x) } if let Ok(x) = okor2(m()) { s(x) } if let Ok(x) = okelse(m()) { s(x) } t(xor(m())); t(xor2(m())); if let Some((x, _)) = zip(m()) { s(x) } t(filter(m(), true)); t(filter(m(), false)); t(take(m())); t(rep(m())); t(ins(m())); t(goi(m())); println!("{}", andt(m()).is_some()); t(nest(Some(m()))); t(flat(Some(m()))); if let Some(Ok(x)) = trans(Ok(m())) { s(x) } t(whl(m())); println!("{}", pan(m())); println!("{}", both(Some([D(3), D(4), D(5), D(6), D(7)]), m()).is_some()); println!("{}", both(m(), Some([D(3), D(4), D(5), D(6), D(7)])).is_some()); } } }
mod bx { use super::*; pub type T = (u8, D, u16, D); pub type O = Option<T>;
fn unwrap(r: O) -> T { r.unwrap() }
fn ask(r: O) -> O { let x = r?; println!("got {}", x.3.0); Some(x) }
fn okor(r: O) -> Result<T, String> { r.ok_or(String::from("no")) }
fn okor2(r: O) -> Result<T, W> { r.ok_or(W { s: String::from("w"), d: D(1), b: [0; 3] }) }
fn okelse(r: O) -> Result<T, D> { r.ok_or_else(|| D(1)) }
fn or(r: O) -> T { r.unwrap_or((1, D(2), 3, D(7))) }
fn xor(r: O) -> O { r.xor(None) }
fn xor2(r: O) -> O { r.xor(Some((1, D(2), 3, D(7)))) }
fn zip(r: O) -> Option<(T, D)> { r.zip(Some(D(1))) }
fn filter(r: O, b: bool) -> O { r.filter(|x| b) }
fn take(mut r: O) -> O { let t = r.take(); println!("{}", r.is_some()); t }
fn rep(mut r: O) -> O { let t = r.replace((1, D(2), 3, D(7))); println!("{}", r.is_some()); t }
fn ins(mut r: O) -> O { let t = r.insert((1, D(2), 3, D(7))); r }
fn goi(mut r: O) -> O { let t = r.get_or_insert_with(|| (1, D(2), 3, D(7))); r }
fn andt(r: O) -> Option<D> { r.and_then(|x| Some(D(2))) }
fn nest(r: Option<O>) -> O { r? }
fn flat(r: Option<O>) -> O { r.flatten() }
fn trans(r: Result<O, String>) -> Option<Result<T, String>> { r.transpose() }
fn whl(r: O) -> O { let mut r = r; let mut q = None; while let Some(x) = r.take() { q = Some(x) } q }
fn pan(r: O) -> u8 { let x = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| { let y = r.unwrap(); if true { panic!("p") } y })); x.is_ok() as u8 }
fn both(r: O, q: O) -> Option<(T, T)> { Some((r?, q?)) }
pub fn go() { let s = |x: T| println!("= {}", x.3.0); let t = |x: O| if let Some(x) = x { s(x) } else { println!("none") }; s(unwrap(Some((1, D(2), 3, D(7))))); s(or(Some((1, D(2), 3, D(7))))); s(or(None));
for i in 0..2 { let m = || if i == 0 { Some((1, D(2), 3, D(7))) } else { None }; t(ask(m())); if let Ok(x) = okor(m()) { s(x) } if let Ok(x) = okor2(m()) { s(x) } if let Ok(x) = okelse(m()) { s(x) } t(xor(m())); t(xor2(m())); if let Some((x, _)) = zip(m()) { s(x) } t(filter(m(), true)); t(filter(m(), false)); t(take(m())); t(rep(m())); t(ins(m())); t(goi(m())); println!("{}", andt(m()).is_some()); t(nest(Some(m()))); t(flat(Some(m()))); if let Some(Ok(x)) = trans(Ok(m())) { s(x) } t(whl(m())); println!("{}", pan(m())); println!("{}", both(Some((1, D(2), 3, D(7))), m()).is_some()); println!("{}", both(m(), Some((1, D(2), 3, D(7)))).is_some()); } } }
mod ox { use super::*; pub type T = (i32, Option<D>, D); pub type O = Option<T>;
fn unwrap(r: O) -> T { r.unwrap() }
fn ask(r: O) -> O { let x = r?; println!("got {}", x.2.0); Some(x) }
fn okor(r: O) -> Result<T, String> { r.ok_or(String::from("no")) }
fn okor2(r: O) -> Result<T, W> { r.ok_or(W { s: String::from("w"), d: D(1), b: [0; 3] }) }
fn okelse(r: O) -> Result<T, D> { r.ok_or_else(|| D(1)) }
fn or(r: O) -> T { r.unwrap_or((3, Some(D(4)), D(7))) }
fn xor(r: O) -> O { r.xor(None) }
fn xor2(r: O) -> O { r.xor(Some((3, Some(D(4)), D(7)))) }
fn zip(r: O) -> Option<(T, D)> { r.zip(Some(D(1))) }
fn filter(r: O, b: bool) -> O { r.filter(|x| b) }
fn take(mut r: O) -> O { let t = r.take(); println!("{}", r.is_some()); t }
fn rep(mut r: O) -> O { let t = r.replace((3, Some(D(4)), D(7))); println!("{}", r.is_some()); t }
fn ins(mut r: O) -> O { let t = r.insert((3, Some(D(4)), D(7))); r }
fn goi(mut r: O) -> O { let t = r.get_or_insert_with(|| (3, Some(D(4)), D(7))); r }
fn andt(r: O) -> Option<D> { r.and_then(|x| Some(D(2))) }
fn nest(r: Option<O>) -> O { r? }
fn flat(r: Option<O>) -> O { r.flatten() }
fn trans(r: Result<O, String>) -> Option<Result<T, String>> { r.transpose() }
fn whl(r: O) -> O { let mut r = r; let mut q = None; while let Some(x) = r.take() { q = Some(x) } q }
fn pan(r: O) -> u8 { let x = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| { let y = r.unwrap(); if true { panic!("p") } y })); x.is_ok() as u8 }
fn both(r: O, q: O) -> Option<(T, T)> { Some((r?, q?)) }
pub fn go() { let s = |x: T| println!("= {}", x.2.0); let t = |x: O| if let Some(x) = x { s(x) } else { println!("none") }; s(unwrap(Some((3, Some(D(4)), D(7))))); s(or(Some((3, Some(D(4)), D(7))))); s(or(None));
for i in 0..2 { let m = || if i == 0 { Some((3, Some(D(4)), D(7))) } else { None }; t(ask(m())); if let Ok(x) = okor(m()) { s(x) } if let Ok(x) = okor2(m()) { s(x) } if let Ok(x) = okelse(m()) { s(x) } t(xor(m())); t(xor2(m())); if let Some((x, _)) = zip(m()) { s(x) } t(filter(m(), true)); t(filter(m(), false)); t(take(m())); t(rep(m())); t(ins(m())); t(goi(m())); println!("{}", andt(m()).is_some()); t(nest(Some(m()))); t(flat(Some(m()))); if let Some(Ok(x)) = trans(Ok(m())) { s(x) } t(whl(m())); println!("{}", pan(m())); println!("{}", both(Some((3, Some(D(4)), D(7))), m()).is_some()); println!("{}", both(m(), Some((3, Some(D(4)), D(7)))).is_some()); } } }
mod wx { use super::*; pub type T = W; pub type O = Option<T>;
fn unwrap(r: O) -> T { r.unwrap() }
fn ask(r: O) -> O { let x = r?; println!("got {}", x.d.0); Some(x) }
fn okor(r: O) -> Result<T, String> { r.ok_or(String::from("no")) }
fn okor2(r: O) -> Result<T, W> { r.ok_or(W { s: String::from("w"), d: D(1), b: [0; 3] }) }
fn okelse(r: O) -> Result<T, D> { r.ok_or_else(|| D(1)) }
fn or(r: O) -> T { r.unwrap_or(W { s: String::from("abc"), d: D(7), b: [1; 3] }) }
fn xor(r: O) -> O { r.xor(None) }
fn xor2(r: O) -> O { r.xor(Some(W { s: String::from("abc"), d: D(7), b: [1; 3] })) }
fn zip(r: O) -> Option<(T, D)> { r.zip(Some(D(1))) }
fn filter(r: O, b: bool) -> O { r.filter(|x| b) }
fn take(mut r: O) -> O { let t = r.take(); println!("{}", r.is_some()); t }
fn rep(mut r: O) -> O { let t = r.replace(W { s: String::from("abc"), d: D(7), b: [1; 3] }); println!("{}", r.is_some()); t }
fn ins(mut r: O) -> O { let t = r.insert(W { s: String::from("abc"), d: D(7), b: [1; 3] }); r }
fn goi(mut r: O) -> O { let t = r.get_or_insert_with(|| W { s: String::from("abc"), d: D(7), b: [1; 3] }); r }
fn andt(r: O) -> Option<D> { r.and_then(|x| Some(D(2))) }
fn nest(r: Option<O>) -> O { r? }
fn flat(r: Option<O>) -> O { r.flatten() }
fn trans(r: Result<O, String>) -> Option<Result<T, String>> { r.transpose() }
fn whl(r: O) -> O { let mut r = r; let mut q = None; while let Some(x) = r.take() { q = Some(x) } q }
fn pan(r: O) -> u8 { let x = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| { let y = r.unwrap(); if true { panic!("p") } y })); x.is_ok() as u8 }
fn both(r: O, q: O) -> Option<(T, T)> { Some((r?, q?)) }
pub fn go() { let s = |x: T| println!("= {}", x.d.0); let t = |x: O| if let Some(x) = x { s(x) } else { println!("none") }; s(unwrap(Some(W { s: String::from("abc"), d: D(7), b: [1; 3] }))); s(or(Some(W { s: String::from("abc"), d: D(7), b: [1; 3] }))); s(or(None));
for i in 0..2 { let m = || if i == 0 { Some(W { s: String::from("abc"), d: D(7), b: [1; 3] }) } else { None }; t(ask(m())); if let Ok(x) = okor(m()) { s(x) } if let Ok(x) = okor2(m()) { s(x) } if let Ok(x) = okelse(m()) { s(x) } t(xor(m())); t(xor2(m())); if let Some((x, _)) = zip(m()) { s(x) } t(filter(m(), true)); t(filter(m(), false)); t(take(m())); t(rep(m())); t(ins(m())); t(goi(m())); println!("{}", andt(m()).is_some()); t(nest(Some(m()))); t(flat(Some(m()))); if let Some(Ok(x)) = trans(Ok(m())) { s(x) } t(whl(m())); println!("{}", pan(m())); println!("{}", both(Some(W { s: String::from("abc"), d: D(7), b: [1; 3] }), m()).is_some()); println!("{}", both(m(), Some(W { s: String::from("abc"), d: D(7), b: [1; 3] })).is_some()); } } }
mod ix { use super::*; pub type T = (D, Box<u8>); pub type O = Option<T>;
fn unwrap(r: O) -> T { r.unwrap() }
fn ask(r: O) -> O { let x = r?; println!("got {}", x.0.0); Some(x) }
fn okor(r: O) -> Result<T, String> { r.ok_or(String::from("no")) }
fn okor2(r: O) -> Result<T, W> { r.ok_or(W { s: String::from("w"), d: D(1), b: [0; 3] }) }
fn okelse(r: O) -> Result<T, D> { r.ok_or_else(|| D(1)) }
fn or(r: O) -> T { r.unwrap_or((D(7), Box::new(3))) }
fn xor(r: O) -> O { r.xor(None) }
fn xor2(r: O) -> O { r.xor(Some((D(7), Box::new(3)))) }
fn zip(r: O) -> Option<(T, D)> { r.zip(Some(D(1))) }
fn filter(r: O, b: bool) -> O { r.filter(|x| b) }
fn take(mut r: O) -> O { let t = r.take(); println!("{}", r.is_some()); t }
fn rep(mut r: O) -> O { let t = r.replace((D(7), Box::new(3))); println!("{}", r.is_some()); t }
fn ins(mut r: O) -> O { let t = r.insert((D(7), Box::new(3))); r }
fn goi(mut r: O) -> O { let t = r.get_or_insert_with(|| (D(7), Box::new(3))); r }
fn andt(r: O) -> Option<D> { r.and_then(|x| Some(D(2))) }
fn nest(r: Option<O>) -> O { r? }
fn flat(r: Option<O>) -> O { r.flatten() }
fn trans(r: Result<O, String>) -> Option<Result<T, String>> { r.transpose() }
fn whl(r: O) -> O { let mut r = r; let mut q = None; while let Some(x) = r.take() { q = Some(x) } q }
fn pan(r: O) -> u8 { let x = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| { let y = r.unwrap(); if true { panic!("p") } y })); x.is_ok() as u8 }
fn both(r: O, q: O) -> Option<(T, T)> { Some((r?, q?)) }
pub fn go() { let s = |x: T| println!("= {}", x.0.0); let t = |x: O| if let Some(x) = x { s(x) } else { println!("none") }; s(unwrap(Some((D(7), Box::new(3))))); s(or(Some((D(7), Box::new(3))))); s(or(None));
for i in 0..2 { let m = || if i == 0 { Some((D(7), Box::new(3))) } else { None }; t(ask(m())); if let Ok(x) = okor(m()) { s(x) } if let Ok(x) = okor2(m()) { s(x) } if let Ok(x) = okelse(m()) { s(x) } t(xor(m())); t(xor2(m())); if let Some((x, _)) = zip(m()) { s(x) } t(filter(m(), true)); t(filter(m(), false)); t(take(m())); t(rep(m())); t(ins(m())); t(goi(m())); println!("{}", andt(m()).is_some()); t(nest(Some(m()))); t(flat(Some(m()))); if let Some(Ok(x)) = trans(Ok(m())) { s(x) } t(whl(m())); println!("{}", pan(m())); println!("{}", both(Some((D(7), Box::new(3))), m()).is_some()); println!("{}", both(m(), Some((D(7), Box::new(3)))).is_some()); } } }
mod vx { use super::*; pub type T = Vec<D>; pub type O = Option<T>;
fn unwrap(r: O) -> T { r.unwrap() }
fn ask(r: O) -> O { let x = r?; println!("got {}", x[1].0); Some(x) }
fn okor(r: O) -> Result<T, String> { r.ok_or(String::from("no")) }
fn okor2(r: O) -> Result<T, W> { r.ok_or(W { s: String::from("w"), d: D(1), b: [0; 3] }) }
fn okelse(r: O) -> Result<T, D> { r.ok_or_else(|| D(1)) }
fn or(r: O) -> T { r.unwrap_or(vec![D(6), D(7)]) }
fn xor(r: O) -> O { r.xor(None) }
fn xor2(r: O) -> O { r.xor(Some(vec![D(6), D(7)])) }
fn zip(r: O) -> Option<(T, D)> { r.zip(Some(D(1))) }
fn filter(r: O, b: bool) -> O { r.filter(|x| b) }
fn take(mut r: O) -> O { let t = r.take(); println!("{}", r.is_some()); t }
fn rep(mut r: O) -> O { let t = r.replace(vec![D(6), D(7)]); println!("{}", r.is_some()); t }
fn ins(mut r: O) -> O { let t = r.insert(vec![D(6), D(7)]); r }
fn goi(mut r: O) -> O { let t = r.get_or_insert_with(|| vec![D(6), D(7)]); r }
fn andt(r: O) -> Option<D> { r.and_then(|x| Some(D(2))) }
fn nest(r: Option<O>) -> O { r? }
fn flat(r: Option<O>) -> O { r.flatten() }
fn trans(r: Result<O, String>) -> Option<Result<T, String>> { r.transpose() }
fn whl(r: O) -> O { let mut r = r; let mut q = None; while let Some(x) = r.take() { q = Some(x) } q }
fn pan(r: O) -> u8 { let x = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| { let y = r.unwrap(); if true { panic!("p") } y })); x.is_ok() as u8 }
fn both(r: O, q: O) -> Option<(T, T)> { Some((r?, q?)) }
pub fn go() { let s = |x: T| println!("= {}", x[1].0); let t = |x: O| if let Some(x) = x { s(x) } else { println!("none") }; s(unwrap(Some(vec![D(6), D(7)]))); s(or(Some(vec![D(6), D(7)]))); s(or(None));
for i in 0..2 { let m = || if i == 0 { Some(vec![D(6), D(7)]) } else { None }; t(ask(m())); if let Ok(x) = okor(m()) { s(x) } if let Ok(x) = okor2(m()) { s(x) } if let Ok(x) = okelse(m()) { s(x) } t(xor(m())); t(xor2(m())); if let Some((x, _)) = zip(m()) { s(x) } t(filter(m(), true)); t(filter(m(), false)); t(take(m())); t(rep(m())); t(ins(m())); t(goi(m())); println!("{}", andt(m()).is_some()); t(nest(Some(m()))); t(flat(Some(m()))); if let Some(Ok(x)) = trans(Ok(m())) { s(x) } t(whl(m())); println!("{}", pan(m())); println!("{}", both(Some(vec![D(6), D(7)]), m()).is_some()); println!("{}", both(m(), Some(vec![D(6), D(7)])).is_some()); } } }
mod nx { use super::*; pub type T = (Option<W>, D); pub type O = Option<T>;
fn unwrap(r: O) -> T { r.unwrap() }
fn ask(r: O) -> O { let x = r?; println!("got {}", x.1.0); Some(x) }
fn okor(r: O) -> Result<T, String> { r.ok_or(String::from("no")) }
fn okor2(r: O) -> Result<T, W> { r.ok_or(W { s: String::from("w"), d: D(1), b: [0; 3] }) }
fn okelse(r: O) -> Result<T, D> { r.ok_or_else(|| D(1)) }
fn or(r: O) -> T { r.unwrap_or((Some(W { s: String::from("i"), d: D(8), b: [2; 3] }), D(7))) }
fn xor(r: O) -> O { r.xor(None) }
fn xor2(r: O) -> O { r.xor(Some((Some(W { s: String::from("i"), d: D(8), b: [2; 3] }), D(7)))) }
fn zip(r: O) -> Option<(T, D)> { r.zip(Some(D(1))) }
fn filter(r: O, b: bool) -> O { r.filter(|x| b) }
fn take(mut r: O) -> O { let t = r.take(); println!("{}", r.is_some()); t }
fn rep(mut r: O) -> O { let t = r.replace((Some(W { s: String::from("i"), d: D(8), b: [2; 3] }), D(7))); println!("{}", r.is_some()); t }
fn ins(mut r: O) -> O { let t = r.insert((Some(W { s: String::from("i"), d: D(8), b: [2; 3] }), D(7))); r }
fn goi(mut r: O) -> O { let t = r.get_or_insert_with(|| (Some(W { s: String::from("i"), d: D(8), b: [2; 3] }), D(7))); r }
fn andt(r: O) -> Option<D> { r.and_then(|x| Some(D(2))) }
fn nest(r: Option<O>) -> O { r? }
fn flat(r: Option<O>) -> O { r.flatten() }
fn trans(r: Result<O, String>) -> Option<Result<T, String>> { r.transpose() }
fn whl(r: O) -> O { let mut r = r; let mut q = None; while let Some(x) = r.take() { q = Some(x) } q }
fn pan(r: O) -> u8 { let x = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| { let y = r.unwrap(); if true { panic!("p") } y })); x.is_ok() as u8 }
fn both(r: O, q: O) -> Option<(T, T)> { Some((r?, q?)) }
pub fn go() { let s = |x: T| println!("= {}", x.1.0); let t = |x: O| if let Some(x) = x { s(x) } else { println!("none") }; s(unwrap(Some((Some(W { s: String::from("i"), d: D(8), b: [2; 3] }), D(7))))); s(or(Some((Some(W { s: String::from("i"), d: D(8), b: [2; 3] }), D(7))))); s(or(None));
for i in 0..2 { let m = || if i == 0 { Some((Some(W { s: String::from("i"), d: D(8), b: [2; 3] }), D(7))) } else { None }; t(ask(m())); if let Ok(x) = okor(m()) { s(x) } if let Ok(x) = okor2(m()) { s(x) } if let Ok(x) = okelse(m()) { s(x) } t(xor(m())); t(xor2(m())); if let Some((x, _)) = zip(m()) { s(x) } t(filter(m(), true)); t(filter(m(), false)); t(take(m())); t(rep(m())); t(ins(m())); t(goi(m())); println!("{}", andt(m()).is_some()); t(nest(Some(m()))); t(flat(Some(m()))); if let Some(Ok(x)) = trans(Ok(m())) { s(x) } t(whl(m())); println!("{}", pan(m())); println!("{}", both(Some((Some(W { s: String::from("i"), d: D(8), b: [2; 3] }), D(7))), m()).is_some()); println!("{}", both(m(), Some((Some(W { s: String::from("i"), d: D(8), b: [2; 3] }), D(7)))).is_some()); } } }
mod rx { use super::*; pub type T = Result<W, String>; pub type O = Option<T>;
fn unwrap(r: O) -> T { r.unwrap() }
fn ask(r: O) -> O { let x = r?; println!("got {}", x.is_ok()); Some(x) }
fn okor(r: O) -> Result<T, String> { r.ok_or(String::from("no")) }
fn okor2(r: O) -> Result<T, W> { r.ok_or(W { s: String::from("w"), d: D(1), b: [0; 3] }) }
fn okelse(r: O) -> Result<T, D> { r.ok_or_else(|| D(1)) }
fn or(r: O) -> T { r.unwrap_or(Err(String::from("deep"))) }
fn xor(r: O) -> O { r.xor(None) }
fn xor2(r: O) -> O { r.xor(Some(Err(String::from("deep")))) }
fn zip(r: O) -> Option<(T, D)> { r.zip(Some(D(1))) }
fn filter(r: O, b: bool) -> O { r.filter(|x| b) }
fn take(mut r: O) -> O { let t = r.take(); println!("{}", r.is_some()); t }
fn rep(mut r: O) -> O { let t = r.replace(Err(String::from("deep"))); println!("{}", r.is_some()); t }
fn ins(mut r: O) -> O { let t = r.insert(Err(String::from("deep"))); r }
fn goi(mut r: O) -> O { let t = r.get_or_insert_with(|| Err(String::from("deep"))); r }
fn andt(r: O) -> Option<D> { r.and_then(|x| Some(D(2))) }
fn nest(r: Option<O>) -> O { r? }
fn flat(r: Option<O>) -> O { r.flatten() }
fn trans(r: Result<O, String>) -> Option<Result<T, String>> { r.transpose() }
fn whl(r: O) -> O { let mut r = r; let mut q = None; while let Some(x) = r.take() { q = Some(x) } q }
fn pan(r: O) -> u8 { let x = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| { let y = r.unwrap(); if true { panic!("p") } y })); x.is_ok() as u8 }
fn both(r: O, q: O) -> Option<(T, T)> { Some((r?, q?)) }
pub fn go() { let s = |x: T| println!("= {}", x.is_ok()); let t = |x: O| if let Some(x) = x { s(x) } else { println!("none") }; s(unwrap(Some(Err(String::from("deep"))))); s(or(Some(Err(String::from("deep"))))); s(or(None));
for i in 0..2 { let m = || if i == 0 { Some(Err(String::from("deep"))) } else { None }; t(ask(m())); if let Ok(x) = okor(m()) { s(x) } if let Ok(x) = okor2(m()) { s(x) } if let Ok(x) = okelse(m()) { s(x) } t(xor(m())); t(xor2(m())); if let Some((x, _)) = zip(m()) { s(x) } t(filter(m(), true)); t(filter(m(), false)); t(take(m())); t(rep(m())); t(ins(m())); t(goi(m())); println!("{}", andt(m()).is_some()); t(nest(Some(m()))); t(flat(Some(m()))); if let Some(Ok(x)) = trans(Ok(m())) { s(x) } t(whl(m())); println!("{}", pan(m())); println!("{}", both(Some(Err(String::from("deep"))), m()).is_some()); println!("{}", both(m(), Some(Err(String::from("deep")))).is_some()); } } }
mod lx { use super::*; pub type T = D; pub type O = Option<T>;
fn unwrap(r: O) -> T { r.unwrap() }
fn ask(r: O) -> O { let x = r?; println!("got {}", x.0); Some(x) }
fn okor(r: O) -> Result<T, String> { r.ok_or(String::from("no")) }
fn okor2(r: O) -> Result<T, W> { r.ok_or(W { s: String::from("w"), d: D(1), b: [0; 3] }) }
fn okelse(r: O) -> Result<T, D> { r.ok_or_else(|| D(1)) }
fn or(r: O) -> T { r.unwrap_or(D(7)) }
fn xor(r: O) -> O { r.xor(None) }
fn xor2(r: O) -> O { r.xor(Some(D(7))) }
fn zip(r: O) -> Option<(T, D)> { r.zip(Some(D(1))) }
fn filter(r: O, b: bool) -> O { r.filter(|x| b) }
fn take(mut r: O) -> O { let t = r.take(); println!("{}", r.is_some()); t }
fn rep(mut r: O) -> O { let t = r.replace(D(7)); println!("{}", r.is_some()); t }
fn ins(mut r: O) -> O { let t = r.insert(D(7)); r }
fn goi(mut r: O) -> O { let t = r.get_or_insert_with(|| D(7)); r }
fn andt(r: O) -> Option<D> { r.and_then(|x| Some(D(2))) }
fn nest(r: Option<O>) -> O { r? }
fn flat(r: Option<O>) -> O { r.flatten() }
fn trans(r: Result<O, String>) -> Option<Result<T, String>> { r.transpose() }
fn whl(r: O) -> O { let mut r = r; let mut q = None; while let Some(x) = r.take() { q = Some(x) } q }
fn pan(r: O) -> u8 { let x = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| { let y = r.unwrap(); if true { panic!("p") } y })); x.is_ok() as u8 }
fn both(r: O, q: O) -> Option<(T, T)> { Some((r?, q?)) }
pub fn go() { let s = |x: T| println!("= {}", x.0); let t = |x: O| if let Some(x) = x { s(x) } else { println!("none") }; s(unwrap(Some(D(7)))); s(or(Some(D(7)))); s(or(None));
for i in 0..2 { let m = || if i == 0 { Some(D(7)) } else { None }; t(ask(m())); if let Ok(x) = okor(m()) { s(x) } if let Ok(x) = okor2(m()) { s(x) } if let Ok(x) = okelse(m()) { s(x) } t(xor(m())); t(xor2(m())); if let Some((x, _)) = zip(m()) { s(x) } t(filter(m(), true)); t(filter(m(), false)); t(take(m())); t(rep(m())); t(ins(m())); t(goi(m())); println!("{}", andt(m()).is_some()); t(nest(Some(m()))); t(flat(Some(m()))); if let Some(Ok(x)) = trans(Ok(m())) { s(x) } t(whl(m())); println!("{}", pan(m())); println!("{}", both(Some(D(7)), m()).is_some()); println!("{}", both(m(), Some(D(7))).is_some()); } } }
fn main() { println!("tx"); tx::go(); println!("ux"); ux::go(); println!("px"); px::go(); println!("ax"); ax::go(); println!("bx"); bx::go(); println!("ox"); ox::go(); println!("wx"); wx::go(); println!("ix"); ix::go(); println!("vx"); vx::go(); println!("nx"); nx::go(); println!("rx"); rx::go(); println!("lx"); lx::go(); }
