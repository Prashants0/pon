use std::sync::*; use std::sync::mpsc::*; use std::sync::atomic::*; use std::thread; use std::rc::Rc; use std::cell::*; use std::time::Duration; use std::panic::*; use std::collections::*;
fn main(){ let mut n=1; let r=catch_unwind(AssertUnwindSafe(||{ n+=1; if n>1 { panic!() } })); println!("{} {}",r.is_err(),n); }
