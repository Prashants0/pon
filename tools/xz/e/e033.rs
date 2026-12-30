use std::sync::*; use std::sync::mpsc::*; use std::sync::atomic::*; use std::thread; use std::rc::Rc; use std::cell::*; use std::time::Duration; use std::panic::*; use std::collections::*;
fn go<'s,T:Send+'s>(s:&'s thread::Scope<'s,'_>, t:T){ s.spawn(move||{ let _t=t; }); } fn main(){ thread::scope(|s|go(s,1)); println!("ok"); }
