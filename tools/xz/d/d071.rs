use std::sync::*; use std::sync::mpsc::*; use std::sync::atomic::*; use std::thread; use std::rc::Rc; use std::cell::*; use std::time::Duration; use std::panic::*; use std::collections::*;
thread_local!{ static A: String = "a".to_string(); } fn main(){ let r:&String=A.with(|a| a); println!("{r}"); }
