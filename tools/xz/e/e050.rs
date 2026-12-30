use std::sync::*; use std::sync::mpsc::*; use std::sync::atomic::*; use std::thread; use std::rc::Rc; use std::cell::*; use std::time::Duration; use std::panic::*; use std::collections::*;
static R: Mutex<Option<Vec<String>>> = Mutex::new(None); fn main(){ R.lock().unwrap().get_or_insert_with(Vec::new).push("a".into()); println!("{:?}",R.lock().unwrap()); }
