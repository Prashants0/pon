use std::sync::*; use std::sync::mpsc::*; use std::sync::atomic::*; use std::thread; use std::rc::Rc; use std::cell::*; use std::time::Duration; use std::panic::*; use std::collections::*;
fn f(n:i32)->i32{ thread_local!{ static X: Cell<i32> = Cell::new(0); } X.with(|x|{ x.set(x.get()+n); if n>0 { f(n-1) } else { x.get() } }) } fn main(){ println!("{}",f(4)); }
