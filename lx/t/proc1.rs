use std::io::{self, BufRead, BufReader, Read, Write};
use std::process::{Command, Stdio, ExitStatus};
use std::time::Duration;
fn nul() -> String { String::from_utf8(vec![97, 0, 98]).unwrap() }
fn show<T: std::fmt::Debug>(name: &str, r: io::Result<T>) { match r { Ok(v) => println!("{name}: ok {v:?}"), Err(e) => println!("{name}: {:?} | {} | {:?}", e.kind(), e, e.raw_os_error()) } }
fn st(name: &str, s: ExitStatus) { println!("{name}: {s} {s:?} {:?} {}", s.code(), s.success()); }
fn main() {
    for c in [0, 1, 2, 126, 127, 128, 137, 255, 256, 300] { st("exit", Command::new("sh").arg("-c").arg(format!("exit {c}")).status().unwrap()); }
    for s in 1..=64 { if [17, 18, 19, 20, 21, 22, 23, 28, 32, 33].contains(&s) { continue; } st(&format!("sig {s}"), Command::new("bash").arg("-c").arg(format!("ulimit -c 0; kill -{s} $$; sleep 1")).status().unwrap()); }
    show("missing", Command::new("/no/such/program").status()); show("missing2", Command::new("no-such-program-lx").output()); show("empty", Command::new("").status()); show("dir", Command::new("/tmp").status()); show("noexec", Command::new("/etc/passwd").status()); show("nul", Command::new(nul()).status()); show("nularg", Command::new("echo").arg(nul()).status()); show("nulenv", Command::new("echo").env("A", nul()).status());
    show("badcwd", Command::new("true").current_dir("/no/such/dir").status()); show("cwd file", Command::new("true").current_dir("/etc/passwd").status());
    std::fs::create_dir("w").unwrap(); let o = Command::new("pwd").current_dir("w").output().unwrap(); println!("{}", String::from_utf8_lossy(&o.stdout).ends_with("/w\n"));
    std::fs::write("noshebang", "echo from script $1\n").unwrap(); std::fs::write("bad", "#!/no/interp\n").unwrap(); std::fs::write("good", "#!/bin/sh\necho good $1; exit 7\n").unwrap(); Command::new("chmod").arg("755").args(["noshebang", "bad", "good"]).status().unwrap();
    for p in ["./noshebang", "./bad", "./good"] { show(p, Command::new(p).arg("arg").output()); show(p, Command::new(p).arg("arg").env("X", "1").output()); show(p, Command::new(p).arg("arg").env("PATH", ".:/bin:/usr/bin").output()); show(p, Command::new(&p[2..]).arg("arg").env("PATH", ".:/bin:/usr/bin").output()); show(p, Command::new(&p[2..]).arg("arg").env("PATH", "").output()); show(p, Command::new(&p[2..]).arg("arg").env("PATH", "/no:/etc/passwd:.").output()); }
    show("cleared", Command::new("ls").env_clear().arg("w").output()); show("cleared env", Command::new("env").env_clear().env("B", "2").env("A", "1").output()); show("rm path", Command::new("ls").env_remove("PATH").arg("w").output()); show("path no", Command::new("ls").env("PATH", "/nowhere").output());
    show("env", Command::new("sh").arg("-c").arg("echo $A-$B-${HOME+x}").env("A", "1 2").env("B", "é").env_remove("HOME").output()); show("eq key", Command::new("env").env_clear().env("A=B", "c").output()); show("empty key", Command::new("env").env_clear().env("", "c").output());
    // pipes
    let mut c = Command::new("cat").stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap(); c.stdin.take().unwrap().write_all(b"through cat\n").unwrap(); let mut s = String::new(); c.stdout.take().unwrap().read_to_string(&mut s).unwrap(); print!("{s}"); st("cat", c.wait().unwrap()); st("again", c.wait().unwrap()); show("kill after", c.kill()); show("try after", c.try_wait());
    let o = Command::new("sh").arg("-c").arg("i=0; while [ $i -lt 20000 ]; do echo out $i; echo err $i >&2; i=$((i+1)); done").output().unwrap(); println!("{} {} {}", o.stdout.len(), o.stderr.len(), o.status);
    let o = Command::new("head").arg("-c").arg("20000000").arg("/dev/zero").output().unwrap(); println!("{}", o.stdout.len());
    let mut c = Command::new("true").stdin(Stdio::piped()).spawn().unwrap(); c.wait().unwrap(); 
    let mut c2 = Command::new("sh").arg("-c").arg("exec 0<&-; sleep 0.2").stdin(Stdio::piped()).spawn().unwrap(); std::thread::sleep(Duration::from_millis(100)); show("epipe", c2.stdin.as_mut().unwrap().write_all(&[0u8; 100000])); c2.wait().unwrap();
    let mut c = Command::new("sleep").arg("20").spawn().unwrap(); show("try", c.try_wait()); show("kill", c.kill()); st("killed", c.wait().unwrap());
    let y = Command::new("yes").stdout(Stdio::piped()).spawn().unwrap(); let mut y = y; let h = Command::new("head").arg("-n2").stdin(y.stdout.take().unwrap()).output().unwrap(); println!("{h:?}"); st("yes", y.wait().unwrap());
    show("null", Command::new("sh").arg("-c").arg("cat; echo x; echo y >&2").stdin(Stdio::null()).stderr(Stdio::null()).output()); show("inherit", { io::stdout().flush().unwrap(); Command::new("echo").arg("inherited").status() });
    let f = std::fs::File::create("o").unwrap(); Command::new("sh").arg("-c").arg("echo a; echo b >&2").stdout(f).stderr(std::fs::File::create("o2").unwrap()).status().unwrap(); print!("{}", std::fs::read_to_string("o").unwrap());
    // what children inherit
    show("fds", Command::new("sh").arg("-c").arg("ls /proc/$$/fd | tr '\\n' ' '").output()); show("sigs", Command::new("sh").arg("-c").arg("grep -E 'Sig(Blk|Ign|Cgt)' /proc/self/status").output()); show("umask", Command::new("sh").arg("-c").arg("umask").output());
    let mut b = Command::new("sort"); b.arg("-r"); println!("{b:?}"); println!("{b:#?}"); b.env("Z", "1").current_dir("/"); println!("{b:?}"); 
    let mut kids = vec![]; for i in 0..60 { kids.push(Command::new("sh").arg("-c").arg(format!("exit {i}")).spawn().unwrap()); } let mut t = 0; for mut k in kids { t += k.wait().unwrap().code().unwrap(); } println!("{t}");
    let c = Command::new("sh").arg("-c").arg("for i in 1 2 3; do echo l$i; done").stdout(Stdio::piped()).spawn().unwrap(); let mut c = c; for l in BufReader::new(c.stdout.take().unwrap()).lines() { println!("{}", l.unwrap()); } c.wait().unwrap();
}
