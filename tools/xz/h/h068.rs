use std::sync::*; use std::sync::mpsc::*; use std::sync::atomic::*; use std::thread; use std::rc::Rc; use std::cell::*; use std::time::Duration; use std::panic::*; use std::collections::*;
static N:AtomicUsize=AtomicUsize::new(0); struct D; impl Drop for D{ fn drop(&mut self){ N.fetch_add(1,Ordering::SeqCst); } }
fn main(){ let (t,r)=channel(); for _ in 0..5 { t.send(D).unwrap() } drop(r.recv()); println!("{}",N.load(Ordering::SeqCst)); drop(r); println!("{}",N.load(Ordering::SeqCst)); println!("{}",t.send(D).is_err()); println!("{}",N.load(Ordering::SeqCst)); }
