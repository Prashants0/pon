use std::sync::*; use std::sync::mpsc::*; use std::sync::atomic::*; use std::thread; use std::rc::Rc; use std::cell::*; use std::time::Duration; use std::panic::*; use std::collections::*;
fn main(){ let b=Barrier::new(2); thread::scope(|s|{ let h=s.spawn(||b.wait().is_leader()); let x=b.wait().is_leader(); println!("{}",x!=h.join().unwrap()); }); }
