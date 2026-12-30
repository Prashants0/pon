use std::sync::*; use std::sync::mpsc::*; use std::sync::atomic::*; use std::thread; use std::rc::Rc; use std::cell::*; use std::time::Duration; use std::panic::*; use std::collections::*;
fn go<'s,'a>(s:&'s thread::Scope<'s,'_>, v:&'a Vec<i32>){ s.spawn(move||println!("{}",v.len())); } fn main(){ let v=vec![1,2]; thread::scope(|s| go(s,&v)); }
