use std::env; use std::ffi::OsString;
fn nul() -> String { String::from_utf8(vec![97, 0, 98]).unwrap() }
fn main() {
    let mut a = env::args_os(); a.next(); for x in a { println!("arg {x:?} {} {}", x.len(), x.to_string_lossy()); }
    let mut v: Vec<(OsString, OsString)> = env::vars_os().collect(); v.sort(); for (k, x) in v { println!("{k:?}={x:?}"); }
    for k in ["A", "EMPTY", "BAD", "NO", "", "A=B", &nul(), "É", "DUP"] { println!("{k:?} {:?} {:?}", env::var(k), env::var_os(k)); }
    println!("{:?}", env::temp_dir()); let e = env::current_exe().unwrap(); println!("{}", e.is_absolute() && e.exists()); println!("{}", env::current_dir().unwrap().is_absolute());
    std::fs::create_dir("gone").unwrap(); env::set_current_dir("gone").unwrap(); std::fs::remove_dir("../gone").unwrap(); println!("{:?}", env::current_dir()); println!("{:?}", env::set_current_dir("/no/such")); println!("{:?}", std::fs::write("x", "")); println!("{:?}", std::process::Command::new("true").status());
    env::set_current_dir("/").unwrap(); println!("{:?}", env::current_dir());
}
