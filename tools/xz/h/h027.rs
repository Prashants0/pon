use std::sync::*; use std::sync::mpsc::*; use std::sync::atomic::*; use std::thread; use std::rc::Rc; use std::cell::*; use std::time::Duration; use std::panic::*; use std::collections::*;
fn main(){ let mut o:Option<&i32>=None; { let v=vec![1,2]; thread::scope(|s|{ o=s.spawn(||v.iter().max()).join().unwrap(); }); } println!("{o:?}"); }
