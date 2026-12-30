use std::sync::*; use std::sync::mpsc::*; use std::sync::atomic::*; use std::thread; use std::rc::Rc; use std::cell::*; use std::time::Duration; use std::panic::*; use std::collections::*;
fn main(){ let mut v=vec![0;4]; thread::scope(|s|{ let (a,b)=v.split_at_mut(2); s.spawn(move||a[0]=1); s.spawn(move||b[0]=2); }); println!("{v:?}"); }
