use std::sync::*; use std::sync::mpsc::*; use std::sync::atomic::*; use std::thread; use std::rc::Rc; use std::cell::*; use std::time::Duration; use std::panic::*; use std::collections::*;
fn main(){ let c=RefCell::new(1); thread::scope(|s|{ s.spawn(move||*c.borrow_mut()+=1); }); println!("k"); }
