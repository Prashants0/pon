use std::process::{Command, Stdio};
fn main() {
    // only commands, no files: with closed descriptors
    let o = Command::new("sh").arg("-c").arg("echo out; echo err >&2; exit 4").output(); eprintln!("{o:?}");
    let mut c = Command::new("cat").stdin(Stdio::null()).stdout(Stdio::piped()).spawn().unwrap(); eprintln!("{:?}", c.wait()); let o = Command::new("sh").arg("-c").arg("ls /proc/$$/fd | tr '\\n' ' '").output().unwrap(); eprintln!("{}", String::from_utf8_lossy(&o.stdout)); println!("end");
}
