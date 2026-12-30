use std::sync::*; use std::sync::mpsc::*; use std::sync::atomic::*; use std::thread; use std::rc::Rc; use std::cell::*; use std::time::Duration; use std::panic::*; use std::collections::*;
fn main(){ let mut v=vec![0;4]; thread::scope(|s|{ for i in 0..4 { let v=&mut v; s.spawn(move||v[i]=i); } }); println!("{v:?}"); }
