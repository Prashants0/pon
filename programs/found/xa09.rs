// Valid Rust refused (with misleading diagnostic): Path, PathBuf, and OsStr do not implement
// PartialEq/Eq/Hash (fs.tovi), and Tovi reports `Path cannot be compared, because it does not
// derive PartialEq` instead of supporting comparison or reporting unsupported cleanly.
use std::path::{Path, PathBuf};

fn main() {
    let a = Path::new("a/b");
    let b = Path::new("a//b");
    println!("{} {}", a == b, PathBuf::from("a/b") == PathBuf::from("a//b"));
}
