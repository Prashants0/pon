use std::sync::*; use std::sync::mpsc::*; use std::sync::atomic::*; use std::thread; use std::rc::Rc; use std::cell::*; use std::time::Duration; use std::panic::*; use std::collections::*;
fn main(){ let r=thread::scope(|a| { let v=vec![1,2,3]; let n=thread::scope(|b|{ let h=b.spawn(||v.len()); h.join().unwrap() }); a.spawn(move||v.len()+n).join().unwrap() }); println!("{r}"); }
