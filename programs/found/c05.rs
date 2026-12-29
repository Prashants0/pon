use std::collections::HashMap;

fn main() {
    let mut m = HashMap::from([(1, 1)]);
    m.reserve(usize::MAX);
    println!("{}", m.len());
}
