use std::sync::*; use std::sync::mpsc::*; use std::sync::atomic::*; use std::thread; use std::rc::Rc; use std::cell::*; use std::time::Duration; use std::panic::*; use std::collections::*;
fn main(){ let o=OnceLock::new(); { let s=String::from("b"); o.set(&s).unwrap(); } println!("{}",o.get().unwrap()); }
