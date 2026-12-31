// rustc --edition=2024 (debug and -O): exits 0, prints "Some(1)".
// Tovi: compile error[missing-trait]: `Rc<String>` does not implement `Hash`.
// crates/tovi_front/src/shared.tovi omits `impl<T: Hash> Hash for Rc<T>`.
use std::collections::HashMap;
use std::rc::Rc;
fn main() {
    let mut m: HashMap<Rc<String>, i32> = HashMap::new();
    m.insert(Rc::new("a".to_string()), 1);
    println!("{:?}", m.get(&Rc::new("a".to_string())));
}
