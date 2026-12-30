use std::sync::*; use std::sync::mpsc::*; use std::sync::atomic::*; use std::thread; use std::rc::Rc; use std::cell::*; use std::time::Duration; use std::panic::*; use std::collections::*;
fn main(){ let mut v=vec![1]; let r=&mut v; let mut w=AssertUnwindSafe(r); let _=catch_unwind(move||{ w.push(2); }); println!("{v:?}"); }
