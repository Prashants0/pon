// Fault (High): sorting more than 20 elements in safe Rust frees memory twice or loses values, if the comparison changes the
// elements through a Cell or RefCell (a counter, a cache, a log in the element). Debug and release: exit 134, 139 or a wrong
// number without a message. Every sort but `sort_by_cached_key`; also `make_contiguous().sort..()`.
// Older than the review (569e96ca too, there from 17 elements on; aa67343a moved the limit to 21).
// Place: crates/pon_front/src/std.pon, `split_sort`: the pivot is a copy of an element in the scratch memory
// (`copy::<T>(pivot, pick)`) and `less(.., refer(pivot))` runs the program's code on that copy. What it changes there is lost,
// and what it frees there still stands in the original. Rust copies the pivot back for types that are not `Freeze`.
// Possible repair: for a type with a Cell inside, do not use a copy (compare with the element at its place, or only merge).
// How to see it: pon run --no-daemon yi01.rs -- 0   (1)
// expected (rustc): 0: 300 elements, counted right: true   1: true
// got: 0: counted right: false   1: killed by a signal (or false)
use std::cell::{Cell, RefCell};
fn main() {
    let key = |i: usize| i * 7919 % 300;
    if std::env::args().nth(1).unwrap() == "0" {
        let mut v: Vec<(usize, Cell<u32>)> = (0..300).map(|i| (key(i), Cell::new(0))).collect();
        let mut calls = 0;
        v.sort_by(|a, b| {
            calls += 1;
            a.1.set(a.1.get() + 1);
            b.1.set(b.1.get() + 1);
            a.0.cmp(&b.0)
        });
        let sum: u32 = v.iter().map(|x| x.1.get()).sum();
        println!("{} elements, counted right: {}", v.len(), sum == 2 * calls);
    } else {
        let mut v: Vec<(usize, RefCell<Vec<usize>>)> = (0..300).map(|i| (key(i), RefCell::new(vec![]))).collect();
        v.sort_by(|a, b| {
            a.1.borrow_mut().push(b.0);
            b.1.borrow_mut().push(a.0);
            a.0.cmp(&b.0)
        });
        println!("{}", v.iter().all(|x| x.1.borrow().iter().all(|k| *k < 300)));
    }
}
