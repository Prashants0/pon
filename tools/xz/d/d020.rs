use std::sync::*; use std::sync::mpsc::*; use std::sync::atomic::*; use std::thread; use std::rc::Rc; use std::cell::*; use std::time::Duration; use std::panic::*; use std::collections::*;
fn main(){ let mut a=[1,2,3,4]; thread::scope(|s|{ for c in a.chunks_mut(2){ s.spawn(move|| for x in c { *x*=2 }); } }); println!("{a:?}"); }
