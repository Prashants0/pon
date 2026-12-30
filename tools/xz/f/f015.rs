use std::sync::*; use std::sync::mpsc::*; use std::sync::atomic::*; use std::thread; use std::rc::Rc; use std::cell::*; use std::time::Duration; use std::panic::*; use std::collections::*;
fn main(){ let mut grid=vec![vec![0i32;4];3]; thread::scope(|s|for (y,row) in grid.iter_mut().enumerate(){ s.spawn(move||for (x,c) in row.iter_mut().enumerate(){ *c=(x*y) as i32 }); }); println!("{grid:?}"); }
