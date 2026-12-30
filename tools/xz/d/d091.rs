use std::sync::*; use std::sync::mpsc::*; use std::sync::atomic::*; use std::thread; use std::rc::Rc; use std::cell::*; use std::time::Duration; use std::panic::*; use std::collections::*;
fn main(){ let (t,r)=channel(); let h=thread::spawn(move||{ for i in 0..3 { t.send(i).unwrap(); } panic!("late") }); println!("{:?}",r.iter().collect::<Vec<i32>>()); println!("{}",h.join().is_err()); }
