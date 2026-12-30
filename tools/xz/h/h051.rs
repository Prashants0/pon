use std::sync::*; use std::sync::mpsc::*; use std::sync::atomic::*; use std::thread; use std::rc::Rc; use std::cell::*; use std::time::Duration; use std::panic::*; use std::collections::*;
fn run<F:FnOnce()->i32+UnwindSafe>(f:F)->i32{ catch_unwind(f).unwrap_or(-1) }
fn main(){ let v=vec![1]; println!("{} {}",run(||v[0]),run(||v[v.len()])); }
