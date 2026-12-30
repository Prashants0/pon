use std::sync::*; use std::sync::mpsc::*; use std::sync::atomic::*; use std::thread; use std::rc::Rc; use std::cell::*; use std::time::Duration; use std::panic::*; use std::collections::*;
thread_local!{ static K:String = "a".into(); } fn main(){ let r:&str=K.with(|k|k.as_str()); println!("{r}"); }
