use std::sync::*; use std::sync::mpsc::*; use std::sync::atomic::*; use std::thread; use std::rc::Rc; use std::cell::*; use std::time::Duration; use std::panic::*; use std::collections::*;
fn main(){ let mut c=Cell::new(1); thread::scope(|s|{ let r=&mut c; s.spawn(move||r.set(2)); }); println!("{c:?}"); }
