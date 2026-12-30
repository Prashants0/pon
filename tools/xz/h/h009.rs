use std::sync::*; use std::sync::mpsc::*; use std::sync::atomic::*; use std::thread; use std::rc::Rc; use std::cell::*; use std::time::Duration; use std::panic::*; use std::collections::*;
fn main(){ let mut v=vec![0;4]; thread::scope(|s|{ let mut i=0; while i<2 { s.spawn(||v.push(1)); i+=1; } }); println!("{v:?}"); }
