use std::sync::*; use std::sync::mpsc::*; use std::sync::atomic::*; use std::thread; use std::rc::Rc; use std::cell::*; use std::time::Duration; use std::panic::*; use std::collections::*;
struct D(i32); impl Drop for D { fn drop(&mut self) { println!("d{}", self.0) } }
fn main(){ let h=thread::spawn(||{ let _d=D(1); thread::sleep(Duration::from_millis(20)); println!("never"); }); drop(h); println!("main ends"); }
