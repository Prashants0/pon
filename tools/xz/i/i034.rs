use std::sync::*; use std::sync::mpsc::*; use std::sync::atomic::*; use std::thread; use std::rc::Rc; use std::cell::*; use std::time::Duration; use std::panic::*; use std::collections::*;
fn main(){ let mut a=Arc::new(vec![1]); let b=a.clone(); Arc::make_mut(&mut a).push(2); println!("{} {}",a.len(),b.len()); }
