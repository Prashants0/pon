use std::sync::*; use std::sync::mpsc::*; use std::sync::atomic::*; use std::thread; use std::rc::Rc; use std::cell::*; use std::time::Duration; use std::panic::*; use std::collections::*;
fn main(){ let mut v=vec![1]; thread::scope(|s|{ thread::Builder::new().name("b".into()).spawn_scoped(s,||v.push(1)).unwrap(); v.push(2); }); }
