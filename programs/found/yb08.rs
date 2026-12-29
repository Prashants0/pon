// Fault (Low): the environment of a child is in another order. Once env() or env_remove() was used, Rust passes it
// sorted by name (BTreeMap); Pon keeps the parent's order and appends the changed names. Without a change Rust passes
// the parent's table as it is; Pon leaves out entries without `=`.
// Place: crates/pon_front/src/sys_darwin.pon, `sys_env_strings`
// How to see it: pon build yb08.rs -o p && env -i B=1 PATH=/usr/bin:/bin C=2 ./p     (debug and --release)
// expected (rustc): ["A=0", "B=1", "C=2", "PATH=/usr/bin:/bin"]
// got:              ["B=1", "PATH=/usr/bin:/bin", "C=2", "A=0"]
use std::process::Command;
fn main() {
    let o = Command::new("env").env("A", "0").output().unwrap();
    println!("{:?}", String::from_utf8(o.stdout).unwrap().lines().collect::<Vec<_>>());
}
