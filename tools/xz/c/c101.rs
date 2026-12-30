use std::sync::*; use std::sync::mpsc::*; use std::sync::atomic::*; use std::thread; use std::rc::Rc; use std::cell::*; use std::time::Duration; use std::panic::*;
fn main(){ let mut o=OnceLock::from(3); if let Some(x)=o.get_mut(){*x+=1;} println!("{:?} {:?} {:?} {}",o.clone(),o.take(),o,o==OnceLock::new()); }
