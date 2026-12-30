use std::sync::*; use std::sync::mpsc::*; use std::sync::atomic::*; use std::thread; use std::rc::Rc; use std::cell::*; use std::time::Duration; use std::panic::*; use std::collections::*;
fn main(){ let t=thread::scope(|s|{ let (tx,rx)=channel(); for i in 0..5 { let tx=tx.clone(); s.spawn(move||tx.send(i*i).unwrap()); } drop(tx); rx.iter().sum::<i32>() }); println!("{t}"); }
