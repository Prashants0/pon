// A panic in a `drop` while a map is emptied left the map with entries that were
// already let go of; the rest of an iterator of a map was never let go of
// after a panic.
use std::collections::HashMap;
use std::panic::{catch_unwind, AssertUnwindSafe};

struct Loud(i32);

impl Drop for Loud {
    fn drop(&mut self) {
        if self.0 == 7 { self.0 = 0; panic!("seven"); }
        println!("drop {}", self.0);
    }
}

fn map(key: i32, value: i32) -> HashMap<i32, Loud> { HashMap::from([(key, Loud(value))]) }

fn main() {
    let mut m = map(1, 7);
    println!("{}", catch_unwind(AssertUnwindSafe(|| m.clear())).is_err());
    println!("{} {}", m.len(), m.contains_key(&1));
    m.insert(1, Loud(2));
    println!("{}", m[&1].0);

    let r = catch_unwind(AssertUnwindSafe(|| {
        let mut all = m.drain();
        let one = all.next();
        println!("{}", one.is_some());
        panic!("while it is lent");
    }));
    println!("{} {}", r.is_err(), m.len());

    let r = catch_unwind(|| {
        let rest = map(3, 4).into_iter();
        println!("{}", rest.len());
        panic!("with a rest");
    });
    println!("{}", r.is_err());
    println!("{}", catch_unwind(|| drop(map(5, 7))).is_err());
    drop(map(5, 6).into_iter());
}
