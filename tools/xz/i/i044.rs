use std::sync::*; use std::sync::mpsc::*; use std::sync::atomic::*; use std::thread; use std::rc::Rc; use std::cell::*; use std::time::Duration; use std::panic::*; use std::collections::*;
fn main(){ let c=Condvar::new(); let m=RwLock::new(1); let g=m.write().unwrap(); let _h=c.wait(g).unwrap(); }
