use std::io::{Read, Write};
use std::process::{Command, Stdio};
fn say(n: &str, r: std::io::Result<std::process::Output>) {
    match r {
        Ok(o) => println!("{n}: {:?} {:?} {:?}", o.status.code(), String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr).len() > 0),
        Err(e) => println!("{n}: {:?} {:?} {e}", e.kind(), e.raw_os_error()),
    }
}
fn main() {
    println!("math {} {} {}", 2.0f64.powf(0.5), 1.0f32.exp(), 10.0f64.ln());
    for cwd in [None, Some("/"), Some("/tmp/odd"), Some("sub"), Some("."), Some(""), Some("/nonexistent"), Some("/etc/passwd"), Some("/tmp/odd/locked")] {
        for prog in ["pwd", "/bin/pwd", "./here", "here", "sub/there", "/tmp/odd/noexec", "/tmp/odd/script", "/tmp/odd/noshebang", "/tmp/odd", "nothing", "", "/etc/passwd/x"] {
            for path in [0, 1, 2, 3, 4, 5, 6] {
                let mut c = Command::new(prog);
                if let Some(d) = cwd { c.current_dir(d); }
                match path {
                    1 => { c.env("PATH", "/tmp/odd"); }
                    2 => { c.env("PATH", ""); }
                    3 => { c.env("PATH", ":/bin:/usr/bin"); }
                    4 => { c.env_remove("PATH"); }
                    5 => { c.env_clear(); }
                    6 => { c.env("PATH", "sub:/tmp/odd/locked:/etc/passwd:/bin"); }
                    _ => {}
                }
                say(&format!("{cwd:?} {prog:?} {path}"), c.output());
            }
        }
    }
    let fds = || String::from_utf8(Command::new("/bin/sh").args(["-c", "ls /proc/self/fd | wc -l"]).output().unwrap().stdout).unwrap();
    println!("fds {}", fds().trim());
    let mut kids = vec![];
    for i in 0..8 {
        let mut k = Command::new("cat").current_dir(if i % 2 == 0 { "/" } else { "/tmp" }).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().unwrap();
        k.stdin.as_mut().unwrap().write_all(format!("kid {i}").as_bytes()).unwrap();
        kids.push(k);
    }
    println!("fds with 8 kids {}", fds().trim());
    for mut k in kids { drop(k.stdin.take()); let mut s = String::new(); k.stdout.take().unwrap().read_to_string(&mut s).unwrap(); println!("{s} {:?}", k.wait().unwrap().code()); }
    println!("fds after {}", fds().trim());
    println!("{:?}", Command::new("sh").args(["-c", "kill -9 $$"]).current_dir("/").status());
    println!("{:?}", Command::new("sh").args(["-c", "yes | head -1; exit 3"]).current_dir("/").output());
    let _ = std::io::stdout().flush();
}
