use std::sync::*; use std::sync::mpsc::*; use std::sync::atomic::*; use std::thread; use std::rc::Rc; use std::cell::*; use std::time::Duration; use std::panic::*; use std::collections::*;
fn main(){ let l=RwLock::new(Cell::new(1)); thread::scope(|s|{ s.spawn(||l.read().unwrap().get()); }); }
