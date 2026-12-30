use std::sync::*; use std::sync::mpsc::*; use std::sync::atomic::*; use std::thread; use std::rc::Rc; use std::cell::*; use std::time::Duration; use std::panic::*;
fn main(){ let m=Mutex::new(1); let g=m.lock().unwrap(); let c=Condvar::new(); let h=c.wait_timeout(g,Duration::ZERO).unwrap(); println!("{g}"); drop(h); }
