use std::sync::*; use std::sync::mpsc::*; use std::sync::atomic::*; use std::thread; use std::rc::Rc; use std::cell::*; use std::time::Duration; use std::panic::*; use std::collections::*;
struct D(&'static str); impl Drop for D{ fn drop(&mut self){ println!("d{}",self.0) } }
fn main(){ let r=thread::spawn(||{ let _a=D("a"); let e=catch_unwind(||{ let _b=D("b"); panic!("x") }).unwrap_err(); let _c=D("c"); resume_unwind(e) }).join(); println!("{:?}",r.map(|_:()|()).unwrap_err().downcast_ref::<&str>()); }
