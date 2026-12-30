use std::sync::*; use std::sync::mpsc::*; use std::sync::atomic::*; use std::thread; use std::rc::Rc; use std::cell::*; use std::time::Duration; use std::panic::*;
fn main(){ let b=Barrier::new(1); println!("{:?} {:?}",b,b.wait()); let o=Once::new(); o.call_once(||println!("1")); o.call_once(||println!("2")); println!("{o:?}"); }
