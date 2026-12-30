use std::sync::*; use std::sync::mpsc::*; use std::sync::atomic::*; use std::thread; use std::rc::Rc; use std::cell::*; use std::time::Duration; use std::panic::*; use std::collections::*;
static L:LazyLock<Vec<i32>>=LazyLock::new(||vec![1]); fn main(){ L.push(1); }
