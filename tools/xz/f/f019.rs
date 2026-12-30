use std::sync::*; use std::sync::mpsc::*; use std::sync::atomic::*; use std::thread; use std::rc::Rc; use std::cell::*; use std::time::Duration; use std::panic::*; use std::collections::*;
fn main(){ let mut o=0; thread::scope(|s|{ let x=1; o=s.spawn(move||x+1).join().unwrap(); }); println!("{o}"); }
