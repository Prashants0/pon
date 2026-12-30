use std::sync::*; use std::sync::mpsc::*; use std::sync::atomic::*; use std::thread; use std::rc::Rc; use std::cell::*; use std::time::Duration; use std::panic::*;
fn main(){ let x=5; let l=LazyLock::new(move||x+1); println!("{}",LazyLock::force(&l)); }
