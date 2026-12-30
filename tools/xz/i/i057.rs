use std::sync::*; use std::sync::mpsc::*; use std::sync::atomic::*; use std::thread; use std::rc::Rc; use std::cell::*; use std::time::Duration; use std::panic::*; use std::collections::*;
fn g(v:&'static [i32])->thread::JoinHandle<usize>{ thread::spawn(move||v.len()) } fn main(){ println!("{}",g(&[1]).join().unwrap()); }
