// Fault (Low): the place of three panics of the library differs from rustc (the message too for `clamp` of a `char`).
// Place: `clamp` of `char` still is a plain assertion of Tovi's library; e927f2ba gave the text only to integers.
// A function value such as `Option::unwrap` reports the place where it is called; rustc names its own library.
// A derived `Clone` over `Option<RefCell<_>>` reports the derive; rustc names its library (a plain RefCell field is right).
// How to see it: tovi run --no-daemon ye03.rs -- 0   (1, 2)
// expected (rustc): 0: ye03.rs:16:35 "min > max. min = 'z', max = 'b'"   1, 2: a place in rustc's library
// got: 0: library, "assertion failed: min <= max"   1: ye03.rs:18:45   2: ye03.rs:10:10 (the derive)
use std::cell::RefCell;

#[derive(Clone)]
struct A {
    r: Option<RefCell<i32>>,
}
fn main() {
    match std::env::args().nth(1).unwrap().as_str() {
        "0" => println!("{}", 'x'.clamp('z', 'b')),
        "1" => {
            let f: fn(Option<i32>) -> i32 = Option::unwrap;
            println!("{}", f(None));
        }
        _ => {
            let a = A { r: Some(RefCell::new(1)) };
            let _g = a.r.as_ref().unwrap().borrow_mut();
            println!("{}", a.clone().r.is_some());
        }
    }
}
