use std::sync::*; use std::sync::mpsc::*; use std::sync::atomic::*; use std::thread; use std::rc::Rc; use std::cell::*; use std::time::Duration; use std::panic::*; use std::collections::*;
fn main(){ let s0=String::from("x"); thread::scope(|s|{ s.spawn(||println!("{s0}")); drop(s0); }); }
