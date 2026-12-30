use std::sync::*; use std::sync::mpsc::*; use std::sync::atomic::*; use std::thread; use std::rc::Rc; use std::cell::*; use std::time::Duration; use std::panic::*; use std::collections::*;
fn par<T:Sync>(v:&[T], f:fn(&T)->u64)->u64{ thread::scope(|s|{ v.chunks(2).map(|c|s.spawn(move||c.iter().map(f).sum::<u64>())).collect::<Vec<_>>().into_iter().map(|h|h.join().unwrap()).sum() }) }
fn main(){ println!("{}",par(&["a","bb","ccc"],|x|x.len() as u64)); }
