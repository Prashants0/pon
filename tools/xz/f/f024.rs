use std::sync::*; use std::sync::mpsc::*; use std::sync::atomic::*; use std::thread; use std::rc::Rc; use std::cell::*; use std::time::Duration; use std::panic::*; use std::collections::*;
fn main(){ let mut fs:Vec<Box<dyn FnMut()+Send>>=vec![]; let mut a=0; fs.push(Box::new(||a+=1)); thread::scope(|s|for f in fs.iter_mut(){ s.spawn(move||f()); }); drop(fs); println!("{a}"); }
