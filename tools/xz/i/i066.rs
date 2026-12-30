use std::sync::*; use std::sync::mpsc::*; use std::sync::atomic::*; use std::thread; use std::rc::Rc; use std::cell::*; use std::time::Duration; use std::panic::*; use std::collections::*;
struct S{ m:Mutex<Vec<i32>> } impl S{ fn a(&self)->impl Iterator<Item=i32>{ let g=self.m.lock().unwrap(); g.iter().copied() } } fn main(){ println!("{}",S{m:Mutex::new(vec![1])}.a().count()); }
