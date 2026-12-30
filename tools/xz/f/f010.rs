use std::sync::*; use std::sync::mpsc::*; use std::sync::atomic::*; use std::thread; use std::rc::Rc; use std::cell::*; use std::time::Duration; use std::panic::*; use std::collections::*;
fn go<'s,'e,F>(s:&'s thread::Scope<'s,'e>, f:F) where F:FnOnce()+Send+'s { s.spawn(f); } fn main(){ let mut a=0; let mut b=0; thread::scope(|s|{ go(s,||a+=1); go(s,||b+=2); }); println!("{a} {b}"); }
