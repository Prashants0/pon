use std::sync::*; use std::sync::mpsc::*; use std::sync::atomic::*; use std::thread; use std::rc::Rc; use std::cell::*; use std::time::Duration; use std::panic::*; use std::collections::*;
fn main(){ let o=OnceLock::new(); let r=o.get_or_init(||String::from("a")); let o2=o; println!("{r}"); let _=o2; }
