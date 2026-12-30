use std::sync::*; use std::sync::mpsc::*; use std::sync::atomic::*; use std::thread; use std::rc::Rc; use std::cell::*; use std::time::Duration; use std::panic::*; use std::collections::*;
fn main(){ let mut a=Arc::new(1); let r=Arc::get_mut(&mut a).unwrap(); let b=a.clone(); *r+=1; println!("{b}"); }
