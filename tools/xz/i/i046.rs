use std::sync::*; use std::sync::mpsc::*; use std::sync::atomic::*; use std::thread; use std::rc::Rc; use std::cell::*; use std::time::Duration; use std::panic::*; use std::collections::*;
fn main(){ let s=String::from("a"); let r=catch_unwind(||s.as_str()).unwrap(); println!("{r}"); }
