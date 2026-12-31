// Fault (Low): Path::with_extension for a name that begins with two dots and has no other: Rust gives "..", Tovi cuts
// the name and appends the new extension.
// Place: crates/tovi_front/src/fs.tovi, `with_extension` (Rust copies all but the old extension, then calls
// set_extension, which finds no file name in ".."); set_extension itself is right
// How to see it: tovi build xc06.rs -o p && ./p     (debug and --release)
// expected (rustc): ".." ".." "a/.."      got: "..z" "." "a/..z"
use std::path::Path;
fn main() {
    println!("{:?} {:?} {:?}", Path::new("..c").with_extension("z"), Path::new("..c").with_extension(""), Path::new("a/..c").with_extension("z"));
}
