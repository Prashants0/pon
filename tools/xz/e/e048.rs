use std::sync::*; use std::sync::mpsc::*; use std::sync::atomic::*; use std::thread; use std::rc::Rc; use std::cell::*; use std::time::Duration; use std::panic::*; use std::collections::*;
static R: OnceLock<Cell<i32>> = OnceLock::new(); fn main(){ println!("{}",R.get().is_none()); }
