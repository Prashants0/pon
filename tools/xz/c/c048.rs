use std::sync::*; use std::sync::mpsc::*; use std::sync::atomic::*; use std::thread; use std::rc::Rc; use std::cell::*; use std::time::Duration; use std::panic::*;
static C:LazyLock<Cell<i32>>=LazyLock::new(||Cell::new(1)); fn main(){}
