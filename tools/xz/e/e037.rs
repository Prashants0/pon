use std::sync::*; use std::sync::mpsc::*; use std::sync::atomic::*; use std::thread; use std::rc::Rc; use std::cell::*; use std::time::Duration; use std::panic::*; use std::collections::*;
fn main(){ let mut v=vec![1]; let n=thread::scope(|s|{ let a=s.spawn(||v.len()); let b=s.spawn(||v.iter().sum::<i32>()); (a.join().unwrap(),b.join().unwrap()) }); v.push(1); println!("{n:?}"); }
