use std::sync::*; use std::sync::mpsc::*; use std::sync::atomic::*; use std::thread; use std::rc::Rc; use std::cell::*; use std::time::Duration; use std::panic::*;
thread_local!{static T:Cell<i32>=const{Cell::new(1)};} fn main(){ T.with(|t|t.set(5)); println!("{} {}",T.get(),thread::spawn(||T.get()).join().unwrap()); }
