// Fault (High): `a == b`, `a < b` and `println!("{a}")` run the program's `eq`, `partial_cmp`, `fmt` on a copy of a small
// variable. What these change through a Cell or RefCell is lost, and what they free there is freed once more: safe Rust with
// a wrong result or a crash. Debug and release. Older than the review (569e96ca, 15532cb0, e978e2a6 too).
// It needs a variable that no other place borrows: a `&a` or `a.1.get()` anywhere puts it into memory and hides the fault.
// BinaryHeap (push, pop, into_sorted_vec) has it from the same cause: `x <= *parent` in `rise` and `sink` of collections.pon.
// Place: crates/pon_front/src/lower/known.rs:29, `ask_trait`: `in_memory` (lower.rs:1381, "for looking at it only") copies a
// variable from locals to memory for the call and never copies it back.
// Possible repair: if `holds_cell` of the type, put the variable into memory in check.rs (`fix_address`) as for `&a`.
// How to see it: pon run --no-daemon yi05.rs -- 0   (1, 2)
// expected (rustc): 0: false 1   1: 3000   2: f 1
// got: 0: false 0   1: debug: exit 134, release: 1000   2: f 0
use std::cell::{Cell, RefCell};
use std::fmt;
struct F(u32, Cell<u32>);
impl PartialEq for F {
    fn eq(&self, o: &F) -> bool { self.1.set(self.1.get() + 1); self.0 == o.0 }
}
impl fmt::Display for F {
    fn fmt(&self, w: &mut fmt::Formatter) -> fmt::Result { self.1.set(self.1.get() + 1); w.write_str("f") }
}
struct L(RefCell<Vec<u64>>);
impl PartialEq for L {
    fn eq(&self, o: &L) -> bool {
        self.0.borrow_mut().push(1);
        o.0.borrow_mut().push(2);
        self.0.borrow().len() == o.0.borrow().len()
    }
}
fn main() {
    match std::env::args().nth(1).unwrap().as_str() {
        "0" => {
            let (a, b) = (F(1, Cell::new(0)), F(2, Cell::new(0)));
            let same = a == b;
            let v = vec![a];
            println!("{same} {}", v[0].1.get());
        }
        "1" => {
            let mut n = 0;
            for i in 0..1000 {
                let (a, b) = (L(RefCell::new(vec![i])), L(RefCell::new(vec![])));
                if a == b { n += 1; }
                let v = vec![a, b];
                n += v[0].0.borrow().len() + v[1].0.borrow().len();
            }
            println!("{n}");
        }
        _ => {
            let a = F(1, Cell::new(0));
            print!("{a} ");
            let v = vec![a];
            println!("{}", v[0].1.get());
        }
    }
}
