use std::sync::*; use std::sync::mpsc::*; use std::sync::atomic::*; use std::thread; use std::rc::Rc; use std::cell::*; use std::time::Duration; use std::panic::*; use std::collections::*;
fn main(){ let t:i32=thread::scope(|s|{ let hs:Vec<_>=(0..3).map(|i| s.spawn(move||i*2)).collect(); hs.into_iter().map(|h|h.join().unwrap()).sum() }); println!("{t}"); }
