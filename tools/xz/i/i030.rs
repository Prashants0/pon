use std::sync::*; use std::sync::mpsc::*; use std::sync::atomic::*; use std::thread; use std::rc::Rc; use std::cell::*; use std::time::Duration; use std::panic::*; use std::collections::*;
fn main(){ let (t,_r)=channel::<Rc<i32>>(); thread::spawn(move||{ let _=t.send(Rc::new(1)); }); }
