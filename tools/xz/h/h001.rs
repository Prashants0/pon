use std::sync::*; use std::sync::mpsc::*; use std::sync::atomic::*; use std::thread; use std::rc::Rc; use std::cell::*; use std::time::Duration; use std::panic::*; use std::collections::*;
fn main(){ let v=vec![1]; let mut r:Vec<&Vec<i32>>=vec![]; thread::scope(|s|{ r.push(&v); s.spawn(||println!("{}",v.len())); }); println!("{r:?}"); }
