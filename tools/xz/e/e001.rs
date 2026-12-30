use std::sync::*; use std::sync::mpsc::*; use std::sync::atomic::*; use std::thread; use std::rc::Rc; use std::cell::*; use std::time::Duration; use std::panic::*; use std::collections::*;
fn main(){ let mut v=vec![1]; thread::scope(|s|{ let mut i=0; loop { s.spawn(||v.push(1)); i+=1; if i>1 { break } } }); println!("{v:?}"); }
