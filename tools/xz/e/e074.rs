use std::sync::*; use std::sync::mpsc::*; use std::sync::atomic::*; use std::thread; use std::rc::Rc; use std::cell::*; use std::time::Duration; use std::panic::*; use std::collections::*;
fn main(){ let e=catch_unwind(||panic!("{}",String::from("a"))); match e { Err(p) if p.is::<String>() => println!("s {}",p.downcast::<String>().unwrap()), Err(_)=>println!("o"), Ok(())=>println!("n") } }
