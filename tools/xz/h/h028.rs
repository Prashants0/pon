use std::sync::*; use std::sync::mpsc::*; use std::sync::atomic::*; use std::thread; use std::rc::Rc; use std::cell::*; use std::time::Duration; use std::panic::*; use std::collections::*;
fn main(){ let r=catch_unwind(||thread::scope(|s|{ s.spawn(||panic!("a")); 5 })); println!("{:?}",r.is_err()); }
