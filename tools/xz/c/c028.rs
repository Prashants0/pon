use std::sync::*; use std::sync::mpsc::*; use std::sync::atomic::*; use std::thread; use std::rc::Rc; use std::cell::*; use std::time::Duration; use std::panic::*;
fn main(){ let s=String::from("a"); let h=thread::spawn(move||s.len()); println!("{} {}",h.join().unwrap(),s); }
