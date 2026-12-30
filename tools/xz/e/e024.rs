use std::sync::*; use std::sync::mpsc::*; use std::sync::atomic::*; use std::thread; use std::rc::Rc; use std::cell::*; use std::time::Duration; use std::panic::*; use std::collections::*;
fn main(){ let mut v=vec![1]; thread::scope(|s|{ if v.len()>5 { s.spawn(||v.push(1)); } else { s.spawn(||v.push(2)); } }); println!("{v:?}"); }
