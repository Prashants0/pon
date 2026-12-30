use std::sync::*; use std::sync::mpsc::*; use std::sync::atomic::*; use std::thread; use std::rc::Rc; use std::cell::*; use std::time::Duration; use std::panic::*; use std::collections::*;
fn main(){ let mut a=[1,2,3,4]; let (l,r)=a.split_at_mut(2); thread::scope(|s|{ s.spawn(||l[0]=9); s.spawn(||r[1]=8); }); println!("{a:?}"); }
