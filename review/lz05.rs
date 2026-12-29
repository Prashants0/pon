// Fault (Low, not new): the message for a NUL byte in `current_dir` is that of the file functions.
// Place: crates/pon_front/src/sys_linux.pon:592 `sys_path(dir)?`; 95027e09 did the same.
// Cure: the text of sys_table, "nul byte found in provided data".
// Expected (rustc): nul byte found in provided data.  Got: file name contained an unexpected NUL byte.
use std::process::Command;
fn main() {
    let dir = String::from_utf8(vec![97, 0, 98]).unwrap();
    println!("{}", Command::new("true").current_dir(dir).status().unwrap_err());
}
