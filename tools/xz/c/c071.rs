use std::sync::*; use std::sync::mpsc::*; use std::sync::atomic::*; use std::thread; use std::rc::Rc; use std::cell::*; use std::time::Duration; use std::panic::*;
fn main(){ let o:OnceLock<String>=OnceLock::new(); let r=o.get_or_init(||"a".into()); let p=o.into_inner(); println!("{r} {p:?}"); }
