use std::sync::*; use std::sync::mpsc::*; use std::sync::atomic::*; use std::thread; use std::rc::Rc; use std::cell::*; use std::time::Duration; use std::panic::*; use std::collections::*;
thread_local!{ static A: RefCell<Vec<&'static str>> = RefCell::new(vec![]); } fn main(){ let s=String::from("x"); A.with(|a|a.borrow_mut().push(&s)); }
