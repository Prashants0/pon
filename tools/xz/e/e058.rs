use std::sync::*; use std::sync::mpsc::*; use std::sync::atomic::*; use std::thread; use std::rc::Rc; use std::cell::*; use std::time::Duration; use std::panic::*; use std::collections::*;
thread_local!{ static A: String = String::from("x"); } fn main(){ A.with(|a|{ thread::spawn(move||println!("{a}")); }); }
