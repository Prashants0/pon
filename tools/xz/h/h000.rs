use std::sync::*; use std::sync::mpsc::*; use std::sync::atomic::*; use std::thread; use std::rc::Rc; use std::cell::*; use std::time::Duration; use std::panic::*; use std::collections::*;
fn main(){ let mut out:Option<thread::ScopedJoinHandle<i32>>=None; thread::scope(|s|{ out=Some(s.spawn(||1)); }); println!("{}",out.is_some()); }
