use std::sync::*; use std::sync::mpsc::*; use std::sync::atomic::*; use std::thread; use std::rc::Rc; use std::cell::*; use std::time::Duration; use std::panic::*;
fn f<'a>(m:RwLock<&'static str>)->RwLock<&'a str>{ m } fn main(){ println!("{:?}",f(RwLock::new("a"))); }
