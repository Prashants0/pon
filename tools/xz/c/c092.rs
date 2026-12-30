use std::sync::*; use std::sync::mpsc::*; use std::sync::atomic::*; use std::thread; use std::rc::Rc; use std::cell::*; use std::time::Duration; use std::panic::*;
fn main(){ let c=Arc::new(AtomicU8::new(1)); let d=c.clone(); let r=catch_unwind(move||{d.store(1,Ordering::SeqCst);}); println!("{} {:?}",r.is_ok(),c); }
