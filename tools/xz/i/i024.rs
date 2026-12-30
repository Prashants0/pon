use std::sync::*; use std::sync::mpsc::*; use std::sync::atomic::*; use std::thread; use std::rc::Rc; use std::cell::*; use std::time::Duration; use std::panic::*; use std::collections::*;
thread_local!{ static K:Cell<i32> = Cell::new(1); } fn main(){ thread::scope(|s|{ K.with(|k|{ s.spawn(||k.get()); }); }); }
