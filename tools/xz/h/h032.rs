use std::sync::*; use std::sync::mpsc::*; use std::sync::atomic::*; use std::thread; use std::rc::Rc; use std::cell::*; use std::time::Duration; use std::panic::*; use std::collections::*;
fn par<T:Send,R:Send>(v:Vec<T>, f:impl Fn(T)->R+Sync)->Vec<R>{ thread::scope(|s|{ let f=&f; let h:Vec<_>=v.into_iter().map(|x|s.spawn(move||f(x))).collect(); h.into_iter().map(|h|h.join().unwrap()).collect() }) }
fn main(){ let k=3; println!("{:?}",par(vec![1,2,3],|x|x*k)); }
