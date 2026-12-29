use std::process::Command;
fn sig() -> String { std::fs::read_to_string("/proc/self/status").unwrap().lines().filter(|l| l.starts_with("Sig") || l.starts_with("Shd")).filter(|l| !l.starts_with("SigQ") && !l.starts_with("SigCgt")).map(|l| format!("{l}; ")).collect() }
fn main() {
    println!("{}", sig());
    println!("{}", String::from_utf8_lossy(&Command::new("grep").arg("-E").arg("Sig(Blk|Ign)").arg("/proc/self/status").output().unwrap().stdout));
    let o = Command::new("sh").arg("-c").arg("trap 'echo child ended' CHLD; sleep 0.1 & wait; sleep 0.1; echo done").output().unwrap(); println!("{:?}", String::from_utf8_lossy(&o.stdout));
    let mut k: Vec<_> = (0..200).map(|i| Command::new("sh").arg("-c").arg(format!("exit {}", i % 7)).spawn().unwrap()).collect();
    let mut sum = 0; for c in &mut k { sum += c.wait().unwrap().code().unwrap(); } println!("sum {sum}");
    let z = std::fs::read_dir("/proc").unwrap().flatten().filter(|e| std::fs::read_to_string(e.path().join("stat")).is_ok_and(|s| { let r = s.rsplit(')').next().unwrap(); let mut w = r.split_whitespace(); w.next() == Some("Z") && w.next().unwrap() == std::process::id().to_string() })).count(); println!("zombies {z}");
}
