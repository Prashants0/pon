// Fault (Low, Linux only, all modes): an ExitStatus of signal 29 or 30 has no name.
// rustc prints `signal: 29 (SIGIO)` and `signal: 30 (SIGPWR)`; Pon prints `signal: 29` and `signal: 30`.
// Place: crates/pon_front/src/sys_linux.pon, `sys_status_text`.
fn main() { for s in [29, 30] { println!("{}", std::process::Command::new("sh").arg("-c").arg(format!("kill -{s} $$")).status().unwrap()); } }
