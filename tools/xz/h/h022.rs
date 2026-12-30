use std::sync::*; use std::sync::mpsc::*; use std::sync::atomic::*; use std::thread; use std::rc::Rc; use std::cell::*; use std::time::Duration; use std::panic::*; use std::collections::*;
fn main(){ let mut m=Mutex::new(1); thread::scope(|s|{ s.spawn(||*m.lock().unwrap()+=1); *m.get_mut().unwrap()+=1; }); println!("{m:?}"); }
