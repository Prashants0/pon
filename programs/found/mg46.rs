// One call of a macro may make several keys of one name: each is a value of its own.
use std::cell::{Cell, RefCell};
macro_rules! two { ($a:ident $b:ident) => {
    fn $a() -> u64 { thread_local! { static X: Cell<u64> = Cell::new(77); } X.get() }
    fn $b() -> String { thread_local! { static X: RefCell<String> = RefCell::new("text".into()); } X.with_borrow(|x| x.clone()) }
} }
two!(a b);
macro_rules! keys { ($($n:ident)*) => { $( mod $n { thread_local! { pub static K: std::cell::Cell<usize> = std::cell::Cell::new(stringify!($n).len()); } } )* } }
keys!(p qq rrr);
fn main() { println!("{} {} {}", a(), b(), a()); println!("{} {} {}", p::K.get(), qq::K.get(), rrr::K.get()); }
