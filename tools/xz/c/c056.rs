use std::sync::*; use std::sync::mpsc::*; use std::sync::atomic::*; use std::thread; use std::rc::Rc; use std::cell::*; use std::time::Duration; use std::panic::*;
fn s<T:Send>(){} fn main(){ s::<LockResult<RwLockReadGuard<i32>>>(); }
