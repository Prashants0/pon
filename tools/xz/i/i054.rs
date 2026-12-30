use std::sync::*; use std::sync::mpsc::*; use std::sync::atomic::*; use std::thread; use std::rc::Rc; use std::cell::*; use std::time::Duration; use std::panic::*; use std::collections::*;
fn g<F:FnOnce()+Send>(f:F){ thread::spawn(f).join().unwrap(); } fn main(){ g(||println!("b")); }
