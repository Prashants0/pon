// Faults (Low), small differences, in debug and --release:
// 1. env::var("S=x") with S=v=w... : getenv of the Mac takes the name up to `=`, Rust hands it on: Ok(value of S).
//    Tovi: Err(NotPresent). (process of the name in sys_darwin.tovi, `sys_var`)
// 2. Command::new("").spawn(): Rust NotFound (os error 2), Tovi PermissionDenied (os error 13). (`sys_launch`)
// 3. A child that inherits stdin after the parent read a line from a file: Rust has read 8192 bytes ahead, Tovi 4096.
// 4. Text of the panic of SystemTime + Duration: Rust "overflow when adding duration to `SystemTime`",
//    Tovi "overflow when adding duration to instant" (time.tovi; the same for subtraction).
// 5. An argument that is not UTF-8: Rust panics with `Err` value: "\xC3(z", Tovi with Utf8Error { .. }
// How to see it: tovi build yb10.rs -o p && seq 1 20000 >n && S=1 ./p <n
// expected (rustc): Ok("1") / NotFound / 100702 / overflow when adding duration to `SystemTime`
// got: Err(NotPresent) / PermissionDenied / 104798 / overflow when adding duration to instant
use std::process::{Command, Stdio};
use std::time::{Duration, SystemTime};
fn main() {
    println!("{:?}", std::env::var("S=x"));
    println!("{:?}", Command::new("").spawn().map(|_| ()).unwrap_err().kind());
    let mut s = String::new();
    std::io::stdin().read_line(&mut s).unwrap();
    let o = Command::new("sh").arg("-c").arg("cat | wc -c").stdin(Stdio::inherit()).output().unwrap();
    println!("{}", String::from_utf8(o.stdout).unwrap().trim());
    println!("{:?}", SystemTime::now() + Duration::MAX);
}
