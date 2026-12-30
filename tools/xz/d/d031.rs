use std::sync::*; use std::sync::mpsc::*; use std::sync::atomic::*; use std::thread; use std::rc::Rc; use std::cell::*; use std::time::Duration; use std::panic::*; use std::collections::*;
fn main(){ let r=catch_unwind(||thread::scope(|s|{ let h=s.spawn(||{ if true{panic!("in")} 1}); h.join().unwrap_or(7) })); println!("{:?}",r.unwrap()); }
