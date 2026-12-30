use std::sync::*; use std::sync::mpsc::*; use std::sync::atomic::*; use std::thread; use std::rc::Rc; use std::cell::*; use std::time::Duration; use std::panic::*; use std::collections::*;
fn go<'s,'a>(s:&'s thread::Scope<'s,'_>, v:&'a Vec<i32>){ s.spawn(||{ thread::sleep(Duration::from_millis(20)); println!("{}",v.len()) }); } fn main(){ thread::scope(|s|{ let v=vec![1]; go(s,&v); }); }
