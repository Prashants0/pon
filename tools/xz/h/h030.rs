use std::sync::*; use std::sync::mpsc::*; use std::sync::atomic::*; use std::thread; use std::rc::Rc; use std::cell::*; use std::time::Duration; use std::panic::*; use std::collections::*;
fn main(){ let f=|s:&thread::Scope|{ s.spawn(||1); }; thread::scope(f); println!("k"); }
