use std::process::{Command, Stdio};
fn show(what: &str, mut c: Command) {
    c.arg("one").arg("").arg("two words").stdin(Stdio::null());
    match c.output() {
        Ok(o) => println!("{what}: {} | {:?} | {:?}", o.status, String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr)),
        Err(e) => println!("{what}: {:?} {:?} {e}", e.kind(), e.raw_os_error()),
    }
    match c.status() { Ok(s) => println!("  status {:?}", s.code()), Err(e) => println!("  status {:?}", e.raw_os_error()) }
    match c.spawn() { Ok(mut k) => println!("  spawn {:?}", k.wait().map(|s| s.code())), Err(e) => println!("  spawn {:?}", e.raw_os_error()) }
}
fn main() {
    let d = std::env::args().nth(1).unwrap();
    for n in ["plain", "empty", "blank", "garbage", "nul", "dir", "noexec", "nointerp", "crlf", "bang", "missing", "elfcut", "dangling", "sub/plain", "plain/x"] {
        show(&format!("{n} abs"), Command::new(format!("{d}/{n}")));
        let mut c = Command::new(format!("./{n}")); c.current_dir(&d); show(&format!("{n} rel cwd"), c);
        let mut c = Command::new(format!("{d}/{n}")); c.env("ZZ", "1"); show(&format!("{n} abs env"), c);
        let mut c = Command::new(format!("{d}/{n}")); c.env_clear(); show(&format!("{n} abs clear"), c);
        let mut c = Command::new(format!("{d}/{n}")); c.env("PATH", "/bin"); show(&format!("{n} abs PATH"), c);
        show(&format!("{n} bare"), Command::new(n));
        let mut c = Command::new(n); c.env("ZZ", "1"); show(&format!("{n} bare env"), c);
        let mut c = Command::new(n); c.env("PATH", &d); show(&format!("{n} bare PATH"), c);
        let mut c = Command::new(n); c.env("PATH", format!("/nowhere:{d}/plain::{d}/a:{d}:/bin")); show(&format!("{n} bare PATHs"), c);
        let mut c = Command::new(n); c.env("PATH", ""); c.current_dir(&d); show(&format!("{n} bare empty PATH cwd"), c);
        let mut c = Command::new(n); c.env_clear(); show(&format!("{n} bare clear"), c);
        let mut c = Command::new(n); c.env_clear().env("PATH", &d); show(&format!("{n} bare clear PATH"), c);
        let mut c = Command::new(n); c.env_remove("PATH"); show(&format!("{n} bare remove"), c);
        let mut c = Command::new(n); c.env_remove("ZZZ"); show(&format!("{n} bare remove other"), c);
        let mut c = Command::new(n); c.current_dir(&d); show(&format!("{n} bare cwd"), c);
    }
    for n in ["ls", "true", "env", ""] {
        let mut c = Command::new(n); c.env_clear(); show(&format!("{n:?} clear"), c);
        let mut c = Command::new(n); c.env("PATH", ""); show(&format!("{n:?} empty PATH"), c);
        let mut c = Command::new(n); c.env("PATH", "/usr/bin/:"); c.current_dir("/nowhere"); show(&format!("{n:?} bad cwd"), c);
    }
}
