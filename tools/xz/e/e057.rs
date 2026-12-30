use std::sync::*; use std::sync::mpsc::*; use std::sync::atomic::*; use std::thread; use std::rc::Rc; use std::cell::*; use std::time::Duration; use std::panic::*; use std::collections::*;
fn main(){ let p=std::marker::PhantomData::<*const u8>; thread::spawn(move||{ let _q=p; }); }
