use std::sync::*; use std::sync::mpsc::*; use std::sync::atomic::*; use std::thread; use std::rc::Rc; use std::cell::*; use std::time::Duration; use std::panic::*; use std::collections::*;
fn f<'a>(m:&'a mut Mutex<Vec<i32>>)->&'a mut i32{ &mut m.get_mut().unwrap()[0] } fn main(){ let mut m=Mutex::new(vec![1]); *f(&mut m)=4; println!("{m:?}"); }
