use std::sync::*; use std::sync::mpsc::*; use std::sync::atomic::*; use std::thread; use std::rc::Rc; use std::cell::*; use std::time::Duration; use std::panic::*;
fn f(s:&'static str)->thread::JoinHandle<usize>{ thread::spawn(move||s.len()) } fn main(){ println!("{}",f("ab").join().unwrap()); }
