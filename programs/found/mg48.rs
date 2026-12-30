// `LocalKey::take` of a key read the first value of the key only after making the
// new one: Rust makes the first value (inside `with`), then the default.
use std::cell::{Cell, RefCell};

struct V(i32);

impl Default for V {
    fn default() -> V {
        println!("default");
        V(0)
    }
}

impl Drop for V {
    fn drop(&mut self) {
        println!("drop {}", self.0);
    }
}

thread_local! {
    static A: Cell<V> = { println!("first of A"); Cell::new(V(1)) };
    static B: RefCell<V> = { println!("first of B"); RefCell::new(V(2)) };
}

fn main() {
    println!("{}", A.take().0);
    println!("{}", B.take().0);
    A.set(V(3));
    B.set(V(4));
    println!("{} {}", A.replace(V(5)).0, B.replace(V(6)).0);
    std::mem::forget((A.take(), B.take()));
}
