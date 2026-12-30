use std::sync::*; use std::sync::mpsc::*; use std::sync::atomic::*; use std::thread; use std::rc::Rc; use std::cell::*; use std::time::Duration; use std::panic::*; use std::collections::*;
fn g<T:UnwindSafe>(_:T){} fn main(){ let v=vec![1]; let mut i=v.iter(); i.next(); g(i); let mut w=vec![1]; g(w.iter_mut()); }
