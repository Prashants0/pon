use std::sync::*; use std::sync::mpsc::*; use std::sync::atomic::*; use std::thread; use std::rc::Rc; use std::cell::*; use std::time::Duration; use std::panic::*;
fn f<'a>(m:&'a OnceLock<&'static str>)->&'a OnceLock<&'a str>{ m } fn main(){ f(&OnceLock::new()); }
