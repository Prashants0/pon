use std::sync::*; use std::sync::mpsc::*; use std::sync::atomic::*; use std::thread; use std::rc::Rc; use std::cell::*; use std::time::Duration; use std::panic::*; use std::collections::*;
fn main(){ let a=AtomicI32::new(0); thread::scope(|s|{ s.spawn(||{ s.spawn(||{ a.fetch_add(2,Ordering::SeqCst); }); a.fetch_add(1,Ordering::SeqCst); }); }); println!("{}",a.into_inner()); }
