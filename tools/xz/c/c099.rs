use std::sync::*; use std::sync::mpsc::*; use std::sync::atomic::*; use std::thread; use std::rc::Rc; use std::cell::*; use std::time::Duration; use std::panic::*;
fn main(){ let l=LazyLock::new(||{println!("i"); String::from("z")}); println!("{} {}",l.len(),*l); println!("{l:?}"); }
