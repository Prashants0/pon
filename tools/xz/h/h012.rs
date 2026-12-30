use std::sync::*; use std::sync::mpsc::*; use std::sync::atomic::*; use std::thread; use std::rc::Rc; use std::cell::*; use std::time::Duration; use std::panic::*; use std::collections::*;
fn go<'s,'e>(s:&'s thread::Scope<'s,'e>, v:&'e [i32]){ s.spawn(move||v.len()); }
fn main(){ thread::scope(|s|{ let v=vec![1,2,3]; go(s,&v); }); println!("ok"); }
