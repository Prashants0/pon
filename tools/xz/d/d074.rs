use std::sync::*; use std::sync::mpsc::*; use std::sync::atomic::*; use std::thread; use std::rc::Rc; use std::cell::*; use std::time::Duration; use std::panic::*; use std::collections::*;
fn f<T>()->i32{ thread_local!{ static X: Cell<i32> = Cell::new(0); } X.set(X.get()+1); X.get() } fn main(){ println!("{} {} {}",f::<i32>(),f::<u8>(),f::<i32>()); }
