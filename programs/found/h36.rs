// d: the fix `move || v.clone().len()` changes nothing, the error stays.
// rustc 1.100.1: refuses: error[E0382]: borrow of moved value: `v`
// Tovi: exit 1: error[use-after-move]: `v`, or a part of it, was moved before this; borrow it there with `&`, or use `.clone()`
// Place: flow: a move into a closure needs a clone before the closure.
fn main() {
    let v = vec![1];
    let c = move || v.len();
    println!("{} {}", c(), v.len());
}
