use std::sync::*; use std::sync::mpsc::*; use std::sync::atomic::*; use std::thread; use std::rc::Rc; use std::cell::*; use std::time::Duration; use std::panic::*; use std::collections::*;
fn main(){ let e:Result<i32,String>=thread::scope(|s|{ let h=s.spawn(||"12x".parse::<i32>().map_err(|e|e.to_string())); let v=h.join().unwrap()?; Ok(v+1) }); println!("{e:?}"); }
