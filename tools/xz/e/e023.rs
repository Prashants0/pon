use std::sync::*; use std::sync::mpsc::*; use std::sync::atomic::*; use std::thread; use std::rc::Rc; use std::cell::*; use std::time::Duration; use std::panic::*; use std::collections::*;
fn main(){ let mut v=vec![1]; thread::scope(|s|{ let f=|x:&mut Vec<i32>| x.push(1); s.spawn(||f(&mut v)); f(&mut v); }); println!("{v:?}"); }
