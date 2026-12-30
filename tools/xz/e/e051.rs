use std::sync::*; use std::sync::mpsc::*; use std::sync::atomic::*; use std::thread; use std::rc::Rc; use std::cell::*; use std::time::Duration; use std::panic::*; use std::collections::*;
fn f()->i32{ println!("made"); 4 } static R: LazyLock<i32> = LazyLock::new(f); fn main(){ println!("start"); println!("{} {}",*R,*R+1); }
