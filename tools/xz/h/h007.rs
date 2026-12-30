use std::sync::*; use std::sync::mpsc::*; use std::sync::atomic::*; use std::thread; use std::rc::Rc; use std::cell::*; use std::time::Duration; use std::panic::*; use std::collections::*;
fn main(){ let mut v=vec![0;4]; thread::scope(|s|{ for (i,x) in v.iter_mut().enumerate(){ s.spawn(move||*x=i); } }); println!("{v:?}"); }
