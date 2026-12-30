use std::sync::*; use std::sync::mpsc::*; use std::sync::atomic::*; use std::thread; use std::rc::Rc; use std::cell::*; use std::time::Duration; use std::panic::*; use std::collections::*;
thread_local!{ static A: i32 = panic!("init"); } fn main(){ println!("{}",catch_unwind(||A.with(|a|*a)).is_err()); println!("{}",catch_unwind(||A.with(|a|*a)).is_err()); }
