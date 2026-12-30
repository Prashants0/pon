use std::sync::*; use std::sync::mpsc::*; use std::sync::atomic::*; use std::thread; use std::rc::Rc; use std::cell::*; use std::time::Duration; use std::panic::*; use std::collections::*;
fn main(){ let r=catch_unwind(||{ let s=String::from("a"); s.as_str() }); println!("{}",r.is_ok()); }
