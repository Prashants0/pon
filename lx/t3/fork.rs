use std::fs::{self, File};
use std::io::{Read, Write};
use std::process::{Command, Stdio};
fn kind(k: usize, write: bool, w: &str) -> Stdio {
    match k { 0 => Stdio::inherit(), 1 => Stdio::null(), 2 => Stdio::piped(),
        _ => if write { Stdio::from(fs::OpenOptions::new().create(true).append(true).open(format!("{w}/sink")).unwrap()) } else { Stdio::from(File::open(format!("{w}/source")).unwrap()) } }
}
fn fds() -> usize { fs::read_dir("/proc/self/fd").map(|d| d.count()).unwrap_or(0) }
fn kids() -> usize {
    let me = std::process::id().to_string(); let mut n = 0;
    if let Ok(d) = fs::read_dir("/proc") { for e in d { let p = e.unwrap().path(); if let Ok(s) = fs::read_to_string(p.join("stat")) {
        if let Some(i) = s.rfind(')') { if s[i + 1..].split_whitespace().nth(1) == Some(me.as_str()) { n += 1; } } } } }
    n
}
fn main() {
    let w = std::env::args().nth(1).unwrap(); let log = std::env::args().nth(2).unwrap();
    let mut out = String::new();
    fs::write(format!("{w}/source"), "from file\n").unwrap();
    let _ = fs::remove_file(format!("{w}/sink"));
    let f0 = fds(); let k0 = kids();
    for i in 0..4 { for o in 0..4 { for e in 0..4 { for cwd in [false, true] {
        let mut c = Command::new("/bin/sh"); c.arg("-c").arg("if [ -e /proc/self/fd/0 ]; then read a; fi; echo \"out $a $PWD\"; echo \"err $a\" >&2; for i in 3 4 5 6 7 8 9; do [ -e /proc/$$/fd/$i ] && echo \"open $i $(readlink /proc/$$/fd/$i)\" ; done; grep Sig /proc/self/status; exit 3");
        if cwd { c.current_dir("/usr"); } else { c.env("ZZ", "1"); }
        c.stdin(kind(i, false, &w)).stdout(kind(o, true, &w)).stderr(kind(e, true, &w));
        match c.spawn() {
            Ok(mut k) => {
                if let Some(mut s) = k.stdin.take() { let _ = s.write_all(b"hi\n"); }
                let mut a = String::new(); let mut b = String::new();
                if let Some(s) = &mut k.stdout { s.read_to_string(&mut a).unwrap(); }
                if let Some(s) = &mut k.stderr { s.read_to_string(&mut b).unwrap(); }
                out.push_str(&format!("{i}{o}{e} {cwd}: {:?} {a:?} {b:?}\n", k.wait().map(|s| s.code())));
            }
            Err(e2) => out.push_str(&format!("{i}{o}{e} {cwd}: {e2}\n")),
        }
    } } } }
    out.push_str(&format!("sink {:?}\n", fs::read_to_string(format!("{w}/sink")).unwrap()));
    let big = "x".repeat(200_000); let long = "n".repeat(300); let deep = "d/".repeat(3000);
    let nul = |a: u8| String::from_utf8(vec![a, 0, 98]).unwrap(); let (n1, n2) = (nul(97), nul(98));
    let busy = fs::OpenOptions::new().append(true).open(format!("{w}/busy")).unwrap();
    for (dir, prog, arg) in [("/nowhere", "/bin/true", ""), (w.as_str(), "./no", ""), ("/etc/passwd", "true", ""), ("", "true", ""), (n1.as_str(), "true", ""), ("/", n2.as_str(), ""), ("/", "true", n1.as_str()),
        ("/", "/bin/true", big.as_str()), (long.as_str(), "true", ""), (deep.as_str(), "true", ""), ("/", long.as_str(), ""), ("/", deep.as_str(), ""), (w.as_str(), "./busy", ""), (w.as_str(), "./loop", ""), (w.as_str(), "loop", ""),
        (w.as_str(), "./shut/x", ""), ("/nowhere", "", ""), ("/", "", ""), ("/", ".", ""), ("/", "/", ""), ("/", "bin/true", ""), ("/usr/bin", "true/", ""), (".", "sub", ""), ("/bin/", "./true", "")] {
        for path in [None, Some("/bin:/usr/bin"), Some("relative:shut:loop:/etc/passwd:/usr/bin")] {
            let mut c = Command::new(prog); c.arg(arg).current_dir(dir); if let Some(p) = path { c.env("PATH", p); }
            let mut cut = dir.to_string(); cut.truncate(12); let mut cut2 = prog.to_string(); cut2.truncate(12);
            match c.output() { Ok(o) => out.push_str(&format!("{cut:?} {cut2:?} {path:?}: {:?}\n", o.status.code())), Err(e) => out.push_str(&format!("{cut:?} {cut2:?} {path:?}: {:?} {:?} {e}\n", e.kind(), e.raw_os_error())) }
        }
    }
    drop(busy);
    for _ in 0..300 { let _ = Command::new("/bin/true").current_dir("/nowhere").stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().is_ok(); let _ = Command::new("no-such-program").current_dir("/").output().is_ok(); }
    out.push_str(&format!("left: fds {} children {}\n", fds() as i64 - f0 as i64, kids() as i64 - k0 as i64));
    fs::write(log, out).unwrap();
}
