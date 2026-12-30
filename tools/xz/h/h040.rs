use std::sync::*; use std::sync::mpsc::*; use std::sync::atomic::*; use std::thread; use std::rc::Rc; use std::cell::*; use std::time::Duration; use std::panic::*; use std::collections::*;
struct D(&'static str); impl Drop for D{ fn drop(&mut self){ println!("d{}",self.0) } }
fn f(b:bool)->(D,i32){ let a=D("a"); let c=D("c"); (a, if b { 1 } else { drop(c); panic_any(()) }) }
fn main(){ f(true); println!("{:?}",catch_unwind(||{ f(false); }).unwrap_err().is::<()>()); }
