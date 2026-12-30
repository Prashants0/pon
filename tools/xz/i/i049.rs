use std::sync::*; use std::sync::mpsc::*; use std::sync::atomic::*; use std::thread; use std::rc::Rc; use std::cell::*; use std::time::Duration; use std::panic::*; use std::collections::*;
fn main(){ let e=catch_unwind(||panic!("a")).unwrap_err(); let s:&'static str=e.downcast_ref::<&'static str>().unwrap(); drop(e); println!("{s}"); }
