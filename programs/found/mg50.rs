// A first value of a key of `thread_local!` with more than 74 letters was refused.
use std::cell::RefCell;
use std::collections::HashMap;

macro_rules! key {
    ($name:ident, $t:ty, $e:expr) => {
        thread_local! {
            pub static $name: RefCell<$t> = RefCell::new({
                let all = $e;
                let some = all.iter().map(|x| x * 2).filter(|x| *x != 4).collect::<Vec<_>>();
                if some.len() > 1 { some } else { all }
            });
        }
    };
}

key!(A, Vec<i32>, vec![1, 2, 3]);
key!(B, Vec<i32>, { let a = 5; vec![a] });

thread_local! {
    static WORDS: RefCell<HashMap<String, i32>> = RefCell::new(HashMap::from([
        ("alpha".to_string(), 1), // a note
        ("beta".to_string(), 2),
        ("a longer \" one".to_string(), 3),
    ]));
}

fn main() {
    println!("{:?} {:?}", A.take(), B.take());
    println!("{} {}", WORDS.with_borrow(|w| w.len()), WORDS.with_borrow(|w| w["a longer \" one"]));
}
