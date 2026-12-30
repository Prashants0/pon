use std::sync::*; use std::sync::mpsc::*; use std::sync::atomic::*; use std::thread; use std::rc::Rc; use std::cell::*; use std::time::Duration; use std::panic::*; use std::collections::*;
fn main(){ let mut n=0; let _=catch_unwind(AssertUnwindSafe(||{ n+=1; })); println!("{n}"); }
