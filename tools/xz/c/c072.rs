use std::sync::*; use std::sync::mpsc::*; use std::sync::atomic::*; use std::thread; use std::rc::Rc; use std::cell::*; use std::time::Duration; use std::panic::*;
fn main(){ let o:OnceLock<String>=OnceLock::new(); let s=String::from("b"); { let r:&str=o.get_or_init(||s); println!("{r}"); } println!("{:?}",o.into_inner()); }
