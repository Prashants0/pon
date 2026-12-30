use std::sync::*; use std::sync::mpsc::*; use std::sync::atomic::*; use std::thread; use std::rc::Rc; use std::cell::*; use std::time::Duration; use std::panic::*; use std::collections::*;
struct A(*const i32); fn main(){ let a=A(&1); thread::spawn(move||{ let b=a; let _=b.0; }).join().unwrap(); }
