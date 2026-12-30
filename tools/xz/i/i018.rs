use std::sync::*; use std::sync::mpsc::*; use std::sync::atomic::*; use std::thread; use std::rc::Rc; use std::cell::*; use std::time::Duration; use std::panic::*; use std::collections::*;
fn main(){ let n=AtomicI32::new(1); let f=||{n.fetch_add(1,Ordering::SeqCst);}; thread::scope(|s|{ s.spawn(f); s.spawn(f); s.spawn(&f); }); println!("{n:?}"); }
