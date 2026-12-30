use std::sync::*; use std::sync::mpsc::*; use std::sync::atomic::*; use std::thread; use std::rc::Rc; use std::cell::*; use std::time::Duration; use std::panic::*;
fn main(){ let mut n=0; thread::spawn(move||{n+=1; println!("{n}");}).join().unwrap(); println!("{n}"); }
