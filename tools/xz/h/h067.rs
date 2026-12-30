use std::sync::*; use std::sync::mpsc::*; use std::sync::atomic::*; use std::thread; use std::rc::Rc; use std::cell::*; use std::time::Duration; use std::panic::*; use std::collections::*;
trait J{ fn go(&self)->i32; } struct A(i32); impl J for A{ fn go(&self)->i32{self.0} }
fn main(){ let v:Vec<Arc<dyn J+Send+Sync>>=vec![Arc::new(A(1)),Arc::new(A(2))]; let h:Vec<_>=v.iter().cloned().map(|j|thread::spawn(move||j.go())).collect(); println!("{}",h.into_iter().map(|h|h.join().unwrap()).sum::<i32>()); }
