use std::sync::*; use std::sync::mpsc::*; use std::sync::atomic::*; use std::thread; use std::rc::Rc; use std::cell::*; use std::time::Duration; use std::panic::*; use std::collections::*;
fn die()->!{ panic_any(3u8) }
fn f(b:bool)->Vec<i32>{ if b { vec![1] } else { die() } }
fn main(){ println!("{:?}",f(true)); println!("{:?}",catch_unwind(||f(false)).unwrap_err().downcast::<u8>()); }
