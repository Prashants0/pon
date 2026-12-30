use std::sync::*; use std::sync::mpsc::*; use std::sync::atomic::*; use std::thread; use std::rc::Rc; use std::cell::*; use std::time::Duration; use std::panic::*; use std::collections::*;
static Q:Mutex<Vec<i32>>=Mutex::new(Vec::new());
fn main(){ let h:Vec<_>=(0..3).map(|i|thread::spawn(move||Q.lock().unwrap().push(i))).collect(); for x in h {x.join().unwrap()} let mut q=Q.lock().unwrap(); q.sort(); println!("{q:?}"); }
