use std::sync::*; use std::sync::mpsc::*; use std::sync::atomic::*; use std::thread; use std::rc::Rc; use std::cell::*; use std::time::Duration; use std::panic::*; use std::collections::*;
fn main(){ let mut n=1; let mut f=||n+=1; thread::scope(|s|{ s.spawn(&mut f); }); println!("{n}"); }
