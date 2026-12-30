use std::sync::*; use std::sync::mpsc::*; use std::sync::atomic::*; use std::thread; use std::rc::Rc; use std::cell::*; use std::time::Duration; use std::panic::*; use std::collections::*;
fn main(){ let mut n=1; thread::scope(|s|{ if n>5 { s.spawn(||n+=1); return } n=2; }); println!("{n}"); }
