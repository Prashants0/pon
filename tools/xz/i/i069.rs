use std::sync::*; use std::sync::mpsc::*; use std::sync::atomic::*; use std::thread; use std::rc::Rc; use std::cell::*; use std::time::Duration; use std::panic::*; use std::collections::*;
fn main(){ let mut g=vec![]; let m=[Mutex::new(1),Mutex::new(2)]; for x in &m { g.push(x.lock().unwrap()) } println!("{}",g.iter().map(|x|**x).sum::<i32>()); }
