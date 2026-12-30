use std::sync::*; use std::sync::mpsc::*; use std::sync::atomic::*; use std::thread; use std::rc::Rc; use std::cell::*; use std::time::Duration; use std::panic::*; use std::collections::*;
fn main(){ let mut b=0; let o=Once::new(); o.call_once(||b=5); o.call_once(||b=6); println!("{b}"); }
