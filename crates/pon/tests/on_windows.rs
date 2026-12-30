//! The `pon` command on Windows itself. `tools/windows.py native` runs many programs there.
#![cfg(windows)]
use std::io::Write;
use std::path::PathBuf;
use std::process::{Command, Stdio};

struct Folder(PathBuf);
impl Folder {
    fn new(name: &str) -> Folder {
        let f = std::env::temp_dir().join(format!("pon-test-{name}-{}", std::process::id()));
        std::fs::create_dir_all(f.join("temp")).unwrap();
        Folder(f)
    }
    fn put(&self, name: &str, text: &str) { std::fs::write(self.0.join(name), text).unwrap(); }
    /// Exit code, stdout and stderr. Nothing stays in the folder for temporary files.
    fn pon(&self, args: &[&str], stdin: &str) -> (i32, String, String) {
        let mut c = Command::new(env!("CARGO_BIN_EXE_pon")).current_dir(&self.0).args(args).env("TMP", self.0.join("temp"))
            .stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
        c.stdin.take().unwrap().write_all(stdin.as_bytes()).unwrap();
        let o = c.wait_with_output().unwrap();
        assert_eq!(std::fs::read_dir(self.0.join("temp")).unwrap().count(), 0, "{args:?} left files behind");
        (o.status.code().unwrap(), String::from_utf8(o.stdout).unwrap(), String::from_utf8(o.stderr).unwrap())
    }
}
impl Drop for Folder { fn drop(&mut self) { let _ = std::fs::remove_dir_all(&self.0); } }

#[test]
fn run_and_build() {
    let f = Folder::new("run");
    f.put("a b.pon", "use std::io::Read;\r\nfn main() {\r\n    let mut s = String::new();\r\n    std::io::stdin().read_to_string(&mut s).unwrap();\r\n    let args: Vec<_> = std::env::args().collect();\r\n    println!(\"{args:?} {s:?} é\");\r\n    std::process::exit(300 + args.len() as i32);\r\n}\r\n");
    let args = ["", "a b", "\"q\"", r"c:\x\", r"y z\", "ä漢", "\t", "--json"];
    let want = |first: &str| format!("{:?} \"in\\n\" é\n", [&[first][..], &args].concat());
    assert_eq!(f.pon(&[&["run", "a b.pon", "--"][..], &args].concat(), "in\n"), (309, want("a b.pon"), String::new()));
    assert_eq!(f.pon(&["build", "--release", "a b.pon"], ""), (0, String::new(), "built a b.exe\n".into()));
    let o = Command::new(f.0.join("a b.exe")).stdin(Stdio::null()).output().unwrap();
    assert_eq!(o.status.code(), Some(301));
    let (code, _, err) = f.pon(&["build", "a b.pon", "-o", "A B.pon"], "");
    assert!(code == 2 && err.contains("would replace the source"), "{err}");
    f.put("bad.pon", "fn main() { let x: i32 = \"\"; }");
    let (code, out, _) = f.pon(&["check", "--json", "bad.pon"], "");
    assert!(code == 1 && out.starts_with("{\"type\":\"error\""), "{out}");
    let (code, _, err) = f.pon(&["check", "none.pon"], "");
    assert!(code == 2 && err.contains("os error 2"), "{err}");
}

#[test]
fn ends() {
    let f = Folder::new("ends");
    f.put("panic.pon", "fn main() { let v = vec![1]; println!(\"{}\", v[v.len()]); }");
    let (code, _, err) = f.pon(&["run", "panic.pon"], "");
    assert!(code == 101 && err.contains("panicked at panic.pon:1:46:\nindex out of bounds: the len is 1 but the index is 1"), "{err}");
    f.put("deep.pon", "fn f(n: u64) -> u64 { let a = [n; 99]; if n == 0 { 0 } else { f(n - 1) + a[(n % 99) as usize] } } fn main() { println!(\"{}\", f(1 << 40)); }");
    let (code, out, err) = f.pon(&["run", "deep.pon"], "");
    assert!(code as u32 == 0xC000_00FD && out.is_empty() && err.contains("stack overflow"), "{code:#x} {out} {err}");
}

#[test]
fn tests_of_programs() {
    let f = Folder::new("tests");
    f.put("t.pon", r#"
#[test] fn good() { println!("quiet"); }
#[test] fn reads() { let mut s = String::new(); assert_eq!(std::io::stdin().read_line(&mut s).unwrap(), 0); }
#[test] fn wrong() { println!("out é"); assert_eq!(1 + 1, 3); }
#[test] #[should_panic(expected = "len is 2 but the index is 7")] fn bounds() { let v = vec![1, 2]; let i = v.len() + 5; println!("{}", v[i]); }
#[test] #[should_panic] fn calm() {}
#[test] #[should_panic(expected = "blue")] fn other() { panic!("red {}", "é".repeat(100_000)); }
#[test] fn exits() { std::process::exit(5); }
#[test] fn aborts() { std::process::abort(); }
#[test] fn endless() { loop { std::thread::sleep(std::time::Duration::from_millis(20)); } }
#[test] fn loud() { let s = "x".repeat(99); for _ in 0..200_000 { println!("{s}"); } panic!("after all"); }
#[test] #[ignore] fn not_now() { panic!(); }
fn main() {}
"#);
    let (code, out, err) = f.pon(&["test", "--timeout", "3", "t.pon"], "");
    assert_eq!((code, &err[..]), (1, ""));
    for text in ["FAILED: 3 passed, 7 failed, 1 ignored\n", "FAILED wrong at t.pon:4: panicked\n", "    out é\n", "left: 2", "FAILED calm at t.pon:6: it did not panic",
        "FAILED other at t.pon:7: panicked, but without \"blue\" in the message", "FAILED exits at t.pon:8: exit code 5\n", "FAILED aborts at t.pon:9: exception 0xc0000409",
        "FAILED endless at t.pon:10: still running after 3 s", "FAILED loud at t.pon:11: panicked\n", "bytes left out", "after all"] {
        assert!(out.contains(text), "{text}\n{out}");
    }
    assert!(!out.contains("quiet"));
    // Many at a time
    f.put("many.pon", &(0..200).map(|n| format!("#[test] fn t{n}() {{ assert!({n} != 150, \"no {n}\"); }}\n")).collect::<String>());
    let (code, out, _) = f.pon(&["test", "--json", "many.pon"], "");
    assert!(code == 1 && out.contains("{\"type\":\"summary\",\"passed\":199,\"failed\":1,"), "{out}");
}
