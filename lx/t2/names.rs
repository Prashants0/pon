use std::process::Command;
fn main() { for i in 1..32 { if [17, 18, 19, 20, 21, 22, 23, 28].contains(&i) { continue; } let s = Command::new("sh").arg("-c").arg(format!("kill -{i} $$")).status().unwrap(); println!("{i} {s} {s:?} {:?}", s.code()); }
 for i in [34, 40, 64] { let s = Command::new("sh").arg("-c").arg(format!("kill -{i} $$")).status().unwrap(); println!("{i} {s}"); } }
