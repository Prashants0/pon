use std::sync::*; use std::sync::mpsc::*; use std::sync::atomic::*; use std::thread; use std::rc::Rc; use std::cell::*; use std::time::Duration; use std::panic::*; use std::collections::*;
fn main(){ let mut keep:Vec<&i32>=vec![]; thread::scope(|s|{ let a=[1,2]; keep.push(s.spawn(move||a[1]).join().as_ref().unwrap()); }); println!("{keep:?}"); }
