use std::sync::*; use std::sync::mpsc::*; use std::sync::atomic::*; use std::thread; use std::rc::Rc; use std::cell::*; use std::time::Duration; use std::panic::*; use std::collections::*;
fn g<T:UnwindSafe>(_:T){} struct S<'a>(&'a mut i32); fn main(){ let mut x=1; g(S(&mut x)); }
