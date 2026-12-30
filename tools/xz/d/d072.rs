use std::sync::*; use std::sync::mpsc::*; use std::sync::atomic::*; use std::thread; use std::rc::Rc; use std::cell::*; use std::time::Duration; use std::panic::*; use std::collections::*;
thread_local!{ static A: Rc<i32> = Rc::new(3); } fn main(){ let r=A.with(|a| a.clone()); println!("{} {}",r,Rc::strong_count(&r)); }
