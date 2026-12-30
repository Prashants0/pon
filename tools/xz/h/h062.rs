use std::sync::*; use std::sync::mpsc::*; use std::sync::atomic::*; use std::thread; use std::rc::Rc; use std::cell::*; use std::time::Duration; use std::panic::*; use std::collections::*;
fn sp<T:Send+'static>(t:T)->thread::JoinHandle<T>{ thread::spawn(move||t) }
fn main(){ println!("{}",sp(vec![1]).join().unwrap().len()); }
