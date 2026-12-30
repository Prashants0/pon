use std::sync::*; use std::sync::mpsc::*; use std::sync::atomic::*; use std::thread; use std::rc::Rc; use std::cell::*; use std::time::Duration; use std::panic::*;
fn main(){ let r=RwLock::new(1); let a=r.read().unwrap(); let b=r.read().unwrap(); println!("{} {:?}",*a+*b,r.try_write().map(|_|()).map_err(|e|e.to_string())); drop((a,b)); *r.write().unwrap()+=1; println!("{r:?}"); }
