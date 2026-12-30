use std::sync::*; use std::sync::mpsc::*; use std::sync::atomic::*; use std::thread; use std::rc::Rc; use std::cell::*; use std::time::Duration; use std::panic::*; use std::collections::*;
fn main(){ let mut v=vec![3,1,2]; let n=thread::scope(|s|{ let h=s.spawn(||{v.sort(); v.len()}); h.join().unwrap() }); v.push(n as i32); println!("{v:?}"); }
