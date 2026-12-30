use std::sync::*; use std::sync::mpsc::*; use std::sync::atomic::*; use std::thread; use std::rc::Rc; use std::cell::*; use std::time::Duration; use std::panic::*;
fn f<T:Send+'static>(t:T)->T{ thread::spawn(move||t).join().unwrap() } fn main(){ println!("{}",f(String::from("a"))); }
