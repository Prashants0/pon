use std::sync::*; use std::sync::mpsc::*; use std::sync::atomic::*; use std::thread; use std::rc::Rc; use std::cell::*; use std::time::Duration; use std::panic::*; use std::collections::*;
struct P<'s,'e>{ s:&'s thread::Scope<'s,'e>, n:Cell<u32> }
impl<'s,'e> P<'s,'e>{ fn add(&self,v:&'e str){ self.n.set(self.n.get()+1); self.s.spawn(move||v.len()); } }
fn main(){ let t="ab".to_string(); let n=thread::scope(|s|{ let p=P{s,n:Cell::new(0)}; p.add(&t); p.add(&t); p.n.get() }); println!("{n}"); }
