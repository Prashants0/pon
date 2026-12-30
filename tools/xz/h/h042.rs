use std::sync::*; use std::sync::mpsc::*; use std::sync::atomic::*; use std::thread; use std::rc::Rc; use std::cell::*; use std::time::Duration; use std::panic::*; use std::collections::*;
fn main(){ let x:u8=loop { break catch_unwind(||->u8{ panic_any(1.5f64) }).map_or_else(|e|*e.downcast::<f64>().unwrap() as u8+1,|v|v) }; println!("{x}"); }
