use std::sync::*; use std::sync::mpsc::*; use std::sync::atomic::*; use std::thread; use std::rc::Rc; use std::cell::*; use std::time::Duration; use std::panic::*; use std::collections::*;
fn f(x:i32)->String{ match x { 0=>"z".to_string(), 1=>panic_any(7i32), _=>resume_unwind(Box::new("q")) } }
fn main(){ for i in 0..3 { match catch_unwind(||f(i)) { Ok(s)=>println!("{s}"), Err(e)=>println!("{:?} {:?}",e.downcast_ref::<i32>(),e.downcast_ref::<&str>()) } } }
