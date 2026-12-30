use std::sync::*; use std::sync::mpsc::*; use std::sync::atomic::*; use std::thread; use std::rc::Rc; use std::cell::*; use std::time::Duration; use std::panic::*;
fn y<T:Sync>(){} fn main(){ y::<MutexGuard<Cell<i32>>>(); }
