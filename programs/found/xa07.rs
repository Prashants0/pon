// Silent wrong Debug output: Metadata::modified() returns SystemTime defined as
// `#[derive(Debug)] pub struct SystemTime { seconds: i64, nanos: u32 }` (fs.tovi),
// printing `SystemTime { seconds: ..., nanos: ... }` instead of Darwin's
// `SystemTime { tv_sec: ..., tv_nsec: ... }` as in rustc --edition 2024 (debug and -O).
use std::fs;

fn main() {
    let t = fs::metadata("/dev/null").unwrap().modified().unwrap();
    let s = format!("{:?}", t);
    println!("has_tv_sec={} has_tv_nsec={}", s.contains("tv_sec"), s.contains("tv_nsec"));
}
