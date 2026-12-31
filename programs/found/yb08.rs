// Fault (repaired): the environment of a child was in another order. Once env() or env_remove() was used, Rust passes it
// sorted by name; Tovi kept the parent's order and appended the changed names.
// It prints only whether it is sorted, because the environment itself is another one in each run.
use std::process::Command;
fn main() {
    let o = Command::new("env").env("MMM", "0").env("A", "1").env("ZZZ", "2").env_remove("HOME").output().unwrap();
    let text = String::from_utf8(o.stdout).unwrap();
    let names: Vec<&str> = text.lines().filter_map(|l| l.split_once('=')).map(|(n, _)| n).filter(|n| ["A", "HOME", "MMM", "PATH", "ZZZ"].contains(n)).collect();
    println!("{names:?}");
}
