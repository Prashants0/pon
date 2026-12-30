use std::sync::*; use std::sync::mpsc::*; use std::sync::atomic::*; use std::thread; use std::rc::Rc; use std::cell::*; use std::time::Duration; use std::panic::*; use std::collections::*;
fn go<'s>(s:&'s thread::Scope<'s,'_>, v:&'s [i32], n:usize){ if n==0 {return} s.spawn(move||{ let _=v[n-1]; go(s,v,n-1) }); }
fn main(){ let v=vec![1,2,3]; thread::scope(|s|go(s,&v,3)); println!("ok"); }
