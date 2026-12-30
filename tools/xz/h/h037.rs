use std::sync::*; use std::sync::mpsc::*; use std::sync::atomic::*; use std::thread; use std::rc::Rc; use std::cell::*; use std::time::Duration; use std::panic::*; use std::collections::*;
fn f(x:Option<u64>)->u64{ x.unwrap_or_else(||panic_any(1u8)) }
fn main(){ println!("{}",f(Some(1))); println!("{:?}",catch_unwind(||f(None)).unwrap_err().downcast::<u8>()); }
