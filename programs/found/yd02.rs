// Fault (Low): "capacity overflow" names the first character of the user's file, a line which has nothing to do with it.
// Rust names a file of its library. Also for Vec::with_capacity, vec![x; n], String::repeat and collect.
// Place: crates/tovi_front/src/library.tovi:31, `fn overflow() { stop("capacity overflow") }`; should be Pos::LIBRARY.
// How to see it: tovi run --no-daemon yd02.rs   (the same with --release)
// expected (rustc): thread 'main' panicked at library/alloc/src/raw_vec/mod.rs:..: capacity overflow
// got: thread 'main' panicked at yd02.rs:1:1: capacity overflow
fn main() {
    let mut v = vec![1, 2];
    v.reserve(usize::MAX);
    println!("{}", v.len());
}
