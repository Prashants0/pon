use std::sync::*; use std::sync::mpsc::*; use std::sync::atomic::*; use std::thread; use std::rc::Rc; use std::cell::*; use std::time::Duration; use std::panic::*;
fn f<'a>(m:LazyLock<&'static str>)->LazyLock<&'a str>{ m } fn main(){ println!("{}",*f(LazyLock::new(||"q"))); }
