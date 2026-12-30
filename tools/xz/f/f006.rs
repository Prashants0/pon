use std::sync::*; use std::sync::mpsc::*; use std::sync::atomic::*; use std::thread; use std::rc::Rc; use std::cell::*; use std::time::Duration; use std::panic::*; use std::collections::*;
fn main(){ let mut a=vec![1,2,3]; let mut x=0; thread::scope(|s|{ s.spawn(||{ println!("{}",a.len()); }); s.spawn(||{ x+=a[0]+a[2]; }); }); a.push(4); println!("{x} {}",a.len()); }
