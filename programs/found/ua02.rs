// WRONG, pre-existing in tovi31. rustc --edition 2024 with or without -O
// panics "capacity overflow" (101), Tovi f6080dc in both modes prints 2.
// reserve_exact does the same. The zero-size exit in lib::widen skips
// the check that len + additional fits in usize even for Vec<()>.
use std::cell::{Cell,RefCell}; fn main(){let mut x=vec![();2];x.reserve(usize::MAX);println!("{}",x.len());}
