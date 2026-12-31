// Valid Rust refused: fs.tovi implements Deref<Target = Path> for PathBuf and Deref<Target = OsStr>
// for OsString, yet Tovi rejects `&PathBuf -> &Path` and `&OsString -> &OsStr` deref coercions
// with error[type-mismatch] (while `&String -> &str` and `&Vec<T> -> &[T]` work).
use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};

fn take_path(p: &Path) -> usize { p.as_os_str().len() }
fn take_os(s: &OsStr) -> usize { s.len() }

fn main() {
    let pb = PathBuf::from("hello/world");
    let os = OsString::from("hello");
    let p: &Path = &pb;
    let s: &OsStr = &os;
    println!("{} {} {} {}", p.as_os_str().len(), s.len(), take_path(&pb), take_os(&os));
}
