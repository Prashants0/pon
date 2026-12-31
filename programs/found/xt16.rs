// Found while this was merged: `hard_link` of a symlink followed it on Linux and macOS alike (link instead of linkat with 0).
use std::{fs, process::Command};
fn main() {
    let d = std::env::temp_dir().join(format!("tovi_xt16_{}", std::process::id())); let _ = fs::remove_dir_all(&d); fs::create_dir_all(&d).unwrap();
    fs::write(d.join("a"), "text").unwrap(); assert!(Command::new("ln").args(["-s", "a"]).arg(d.join("s")).status().unwrap().success());
    println!("{:?}", fs::hard_link(d.join("s"), d.join("h"))); println!("{} {:?}", fs::symlink_metadata(d.join("h")).unwrap().file_type().is_symlink(), fs::read_link(d.join("h")));
    println!("{:?} {}", fs::hard_link(d.join("no"), d.join("x")).unwrap_err().kind(), fs::metadata(d.join("a")).unwrap().created().is_ok()); fs::remove_dir_all(&d).unwrap();
}
