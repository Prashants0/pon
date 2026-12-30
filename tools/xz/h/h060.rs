use std::sync::*; use std::sync::mpsc::*; use std::sync::atomic::*; use std::thread; use std::rc::Rc; use std::cell::*; use std::time::Duration; use std::panic::*; use std::collections::*;
struct W(*mut i32); unsafe impl Send for W{}
fn main(){ let mut n=1; let w=W(&mut n); thread::spawn(move||{ let w=w; unsafe{ *w.0+=1 } }).join().unwrap(); println!("{n}"); }
