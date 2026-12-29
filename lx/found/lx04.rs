// Fault (Low, Linux only, all modes): with an empty TMPDIR (TMPDIR= ./program) temp_dir() is another folder.
// rustc prints `""`; Pon prints `"/tmp"`. The base is right on the Mac. Place: crates/pon_front/src/sys_linux.pon, `temp_dir`.
fn main() { println!("{:?}", std::env::temp_dir()); }
