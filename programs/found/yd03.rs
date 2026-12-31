// Fault (Low): places that differ from Rust's, each with an argument:
//   0  RefCell::clone            Rust: yd03.rs:24:24, Tovi: library
//   1  derived Clone over RefCell Rust: the derive, yd03.rs:13:10, Tovi: library
//   2  Duration /= 0             Rust: yd03.rs:33:13, Tovi: library
//   3  Vec::remove(&mut v, 3)    Rust: yd03.rs:38:21 (start of the path), Tovi: 38:26 (the name)
//   4  v.swap_remove(5)          Rust: library, Tovi: yd03.rs:42:15 (harmless; also to_digit, from_digit, pow, abs,
//                                next_power_of_two, next_multiple_of, clamp of Strings)
// The library place is printed as library/tovi:0:0 in debug and :1:0 with --release.
// Place: crates/tovi_front/src/lower.rs, `tracks` (the list of library functions that name their caller).
// How to see it: tovi run --no-daemon yd03.rs -- 0   (.. 4, the same with --release), compared with rustc
use std::cell::RefCell;
use std::time::Duration;
#[derive(Clone)]
struct Node {
    a: RefCell<i32>,
}
fn main() {
    let k: usize = std::env::args().nth(1).unwrap().parse().unwrap();
    let zero = std::env::args().count() as u32 - 2;
    match k {
        0 => {
            let c = RefCell::new(1);
            let _g = c.borrow_mut();
            let _d = c.clone();
        }
        1 => {
            let n = Node { a: RefCell::new(1) };
            let _g = n.a.borrow_mut();
            let _m = n.clone();
        }
        2 => {
            let mut d = Duration::from_secs(1);
            d /= zero;
            println!("{d:?}");
        }
        3 => {
            let mut v = vec![1];
            let _ = Vec::remove(&mut v, 3);
        }
        _ => {
            let mut v = vec![1];
            v.swap_remove(5);
        }
    }
}
