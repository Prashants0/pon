use std::sync::*; use std::sync::mpsc::*; use std::sync::atomic::*; use std::thread; use std::rc::Rc; use std::cell::*; use std::time::Duration; use std::panic::*;
fn f<T:'static>(t:T){ thread::spawn(move||{drop(t);}); } fn main(){ f(1); }
