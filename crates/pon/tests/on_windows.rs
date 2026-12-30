//! The `pon` command on Windows itself. `tools/windows.py native` runs many programs there.
#![cfg(windows)]
use std::ffi::OsString;
use std::io::{BufRead, BufReader, Write};
use std::os::windows::ffi::OsStringExt;
use std::os::windows::io::AsRawHandle;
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

/// Another file is not taken for one whose name is not Unicode. Arguments of the program may be anything.
#[test]
fn names_that_are_not_unicode() {
    let f = Folder::new("names");
    let odd = OsString::from_wide(&[b'x' as u16, 0xD800, b'.' as u16, b'r' as u16, b's' as u16]);
    std::fs::write(f.0.join(&odd), "fn main() { println!(\"first\"); }").unwrap();
    f.put("x\u{fffd}.rs", "fn main() { println!(\"second {:?}\", std::env::args_os().last()); }");
    let pon = |args: &[&std::ffi::OsStr]| {
        let o = Command::new(env!("CARGO_BIN_EXE_pon")).current_dir(&f.0).args(args).output().unwrap();
        (o.status.code().unwrap(), String::from_utf8(o.stdout).unwrap(), String::from_utf8(o.stderr).unwrap())
    };
    for args in [&["run".as_ref(), &*odd][..], &["check".as_ref(), &odd], &["build".as_ref(), "-o".as_ref(), "--".as_ref(), &odd],
        &["build".as_ref(), "-o".as_ref(), "a".as_ref(), "-o".as_ref(), "--".as_ref(), &odd], &["build".as_ref(), &odd, "--".as_ref()]] {
        let (code, out, err) = pon(args);
        assert!(code == 2 && out.is_empty() && err.contains("not valid Unicode"), "{code} {out} {err}");
    }
    assert_eq!(pon(&["run".as_ref(), "x\u{fffd}.rs".as_ref(), "--".as_ref(), &odd]), (0, "second Some(\"x\\u{d800}.rs\")\n".into(), String::new()));
    // The output may have any name, and the last one counts.
    let out = OsString::from_wide(&[b'y' as u16, 0xDC00, b'.' as u16, b'e' as u16, b'x' as u16, b'e' as u16]);
    assert_eq!(pon(&["build".as_ref(), "-o".as_ref(), &odd, "x\u{fffd}.rs".as_ref(), "-o".as_ref(), &out]).0, 0);
    assert_eq!(std::fs::read(f.0.join(&odd)).unwrap(), b"fn main() { println!(\"first\"); }");
    assert!(!f.0.join("y\u{fffd}.exe").exists());
    assert!(Command::new(f.0.join(&out)).output().unwrap().stdout.starts_with(b"second Some("));
}

/// A program that starts many others does not collect handles.
#[test]
fn handles_are_given_back() {
    #[link(name = "kernel32")]
    unsafe extern "system" { fn GetProcessHandleCount(process: *mut std::ffi::c_void, n: *mut u32) -> i32; }
    let f = Folder::new("handles");
    f.put("h.rs", r#"
use std::io::{Read, Write};
use std::process::{Command, Stdio};
fn main() {
    if std::env::args().count() > 1 { let mut s = String::new(); std::io::stdin().read_line(&mut s).unwrap(); println!("{s}"); return }
    let me = std::env::current_exe().unwrap();
    for _ in 0..4 {
        for _ in 0..15 {
            Command::new(&me).arg("x").output().unwrap();
            let mut c = Command::new(&me).arg("x").stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
            c.stdin.take().unwrap().write_all(b"abc\n").unwrap();
            let mut s = String::new();
            c.stdout.as_mut().unwrap().read_to_string(&mut s).unwrap();
            assert_eq!(s, "abc\n\n");
            c.wait_with_output().unwrap();
        }
        println!("round");
        std::io::stdin().read_line(&mut String::new()).unwrap();
    }
}"#);
    assert_eq!(f.pon(&["build", "h.rs"], "").0, 0);
    let mut c = Command::new(f.0.join("h.exe")).stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
    let (mut to, mut from) = (c.stdin.take().unwrap(), BufReader::new(c.stdout.take().unwrap()));
    let mut counts = vec![];
    for _ in 0..4 {
        let mut line = String::new();
        from.read_line(&mut line).unwrap();
        assert_eq!(line, "round\n");
        let mut n = 0;
        // SAFETY: the process still runs, as it waits for our answer.
        assert!(unsafe { GetProcessHandleCount(c.as_raw_handle().cast(), &mut n) } != 0);
        counts.push(n);
        to.write_all(b"\n").unwrap();
    }
    assert!(c.wait().unwrap().success());
    // A few may come and go with threads of the system.
    assert!(counts[3] < counts[0] + 10, "{counts:?}");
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
    // Nothing went wrong here: only the number is that of an exception.
    f.put("own.pon", "fn main() { std::process::exit(-1073741819); }");
    assert_eq!(f.pon(&["run", "own.pon"], ""), (0xC000_0005u32 as i32, String::new(), "pon: the program ended with exit code 0xc0000005, which stands for an exception\n".into()));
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
        "FAILED other at t.pon:7: panicked, but without \"blue\" in the message", "FAILED exits at t.pon:8: exit code 5\n", "FAILED aborts at t.pon:9: exit code 0xc0000409, which `abort` gives\n",
        "FAILED endless at t.pon:10: still running after 3 s", "FAILED loud at t.pon:11: panicked\n", "bytes left out", "after all"] {
        assert!(out.contains(text), "{text}\n{out}");
    }
    assert!(!out.contains("quiet"));
    // Many at a time
    f.put("many.pon", &(0..200).map(|n| format!("#[test] fn t{n}() {{ assert!({n} != 150, \"no {n}\"); }}\n")).collect::<String>());
    let (code, out, _) = f.pon(&["test", "--json", "many.pon"], "");
    assert!(code == 1 && out.contains("{\"type\":\"summary\",\"passed\":199,\"failed\":1,"), "{out}");
}
