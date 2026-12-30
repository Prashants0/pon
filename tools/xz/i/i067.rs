use std::sync::*; use std::sync::mpsc::*; use std::sync::atomic::*; use std::thread; use std::rc::Rc; use std::cell::*; use std::time::Duration; use std::panic::*; use std::collections::*;
struct S{ m:Mutex<Vec<i32>> } impl S{ fn a(&self,f:impl Fn(&i32)){ for x in self.m.lock().unwrap().iter() { f(x) } } } fn main(){ S{m:Mutex::new(vec![1,2])}.a(|x|println!("{x}")); }
