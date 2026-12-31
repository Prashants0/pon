// rustc: the observer sees [1] and [3], exit 101. Tovi 03c6e6b3 (and d5a445be): both modes: the observer reads the freed vector of a dropped element (use after free, garbage). 569e96ca runs no drops on a panic, so not there.
use std::cell::RefCell; use std::rc::Rc;
struct G(Vec<i32>); impl Drop for G { fn drop(&mut self) { println!("drop {:?}", self.0); } }
struct Look(Rc<RefCell<Vec<G>>>); impl Drop for Look { fn drop(&mut self) { for g in self.0.borrow().iter() { println!("sees {:?}", g.0); } } }
fn main() { let v = Rc::new(RefCell::new(vec![G(vec![1]), G(vec![2]), G(vec![3])])); let _l = Look(v.clone());
    v.borrow_mut().retain(|g| { if g.0[0] == 3 { panic!("x"); } g.0[0] != 2 }); }
