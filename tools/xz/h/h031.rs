use std::sync::*; use std::sync::mpsc::*; use std::sync::atomic::*; use std::thread; use std::rc::Rc; use std::cell::*; use std::time::Duration; use std::panic::*; use std::collections::*;
fn cb<'s>(s:&'s thread::Scope<'s,'_>)->i32{ s.spawn(||41).join().unwrap()+1 }
fn main(){ println!("{}",thread::scope(cb)); }
