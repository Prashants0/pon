use std::sync::*; use std::sync::mpsc::*; use std::sync::atomic::*; use std::thread; use std::rc::Rc; use std::cell::*; use std::time::Duration; use std::panic::*; use std::collections::*;
fn go<'s>(s:&'s thread::Scope<'s,'_>, v:&'s mut Vec<i32>){ s.spawn(move||v.push(1)); } fn main(){ let mut v=vec![1]; thread::scope(|s|{ go(s,&mut v); println!("{}",v.len()); }); }
