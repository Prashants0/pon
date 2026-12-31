// a: size_hint is weaker than in Rust.
// rustc 1.100.1: prints `(6, Some(6)) | (4, Some(4)) | (1, None)`
// Tovi: prints `(0, None) | (0, None) | (0, None)`
// Place: std.tovi `FlatMap`, `Flatten`, `Successors`: no knowledge of arrays of fixed length; (0, ..) for a first value that is there.
fn main() {
    println!("{:?}", (0..3).flat_map(|x| [x, x]).size_hint());
    println!("{:?}", [[1, 2], [3, 4]].into_iter().flatten().size_hint());
    println!("{:?}", std::iter::successors(Some(1), |x| Some(x + 1)).size_hint());
}
