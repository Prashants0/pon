use std::sync::*; use std::sync::mpsc::*; use std::sync::atomic::*; use std::thread; use std::rc::Rc; use std::cell::*; use std::time::Duration; use std::panic::*; use std::collections::*;
fn main(){ let mut n=1; let r=catch_unwind(||{ n+=1; }); println!("{} {}",r.is_err(),n); }
