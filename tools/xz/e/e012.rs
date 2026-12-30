use std::sync::*; use std::sync::mpsc::*; use std::sync::atomic::*; use std::thread; use std::rc::Rc; use std::cell::*; use std::time::Duration; use std::panic::*; use std::collections::*;
fn main(){ let mut v=vec![1]; thread::scope(|s|{ s.spawn(||{ let r=&mut v; s.spawn(move||r.push(1)); }); }); println!("{v:?}"); }
