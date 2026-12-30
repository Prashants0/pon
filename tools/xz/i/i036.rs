use std::sync::*; use std::sync::mpsc::*; use std::sync::atomic::*; use std::thread; use std::rc::Rc; use std::cell::*; use std::time::Duration; use std::panic::*; use std::collections::*;
fn main(){ let mut o=OnceLock::new(); let r=o.get_or_init(||1); o.take(); println!("{r}"); }
