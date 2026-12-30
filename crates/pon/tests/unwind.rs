//! Compare externally visible drops with Rust 2024, including partial moves.
use std::{fs, process::Command};

const CASES: &str = r#"
struct G(i32);
impl Drop for G {
    fn drop(&mut self) {
        println!("drop {}", self.0);
        if self.0 == 77 { panic!("in drop"); }
    }
}
struct Pair { a: G, b: G }
fn take(_a: G, _b: G) {}
fn fail() -> G { let _in_call = G(8); panic!("stop"); }
trait Go { fn go(&self); }
impl Go for G { fn go(&self) { let _in_dyn = G(5); fail(); } }
fn dispatch(x: &dyn Go) { x.go(); }
fn change(v: &mut Vec<G>) { v.push(G(7)); fail(); }
fn middle(n: usize) -> G { if n == 0 { fail(); } middle(n - 1) }
fn pending() -> G { let _g = G(77); G(30) }
fn moved(_x: G) { fail(); }
struct Wrapped { x: G, y: G }
impl Drop for Wrapped { fn drop(&mut self) { panic!("wrapped"); } }
fn main() {
    let n: usize = std::env::args().nth(1).unwrap().parse().unwrap();
    let _outer = G(1);
    let _inner = G(2);
    match n {
        0 => { let z = n as i32; println!("{}", 3 / z); }
        1 => { let a = [3]; println!("{}", a[n]); }
        2 => take(G(3), fail()),
        3 => { let _pair = Pair { a: G(4), b: fail() }; }
        4 => for x in vec![G(3), G(4), G(5)] { let _body = G(6); if x.0 == 4 { fail(); } }
        5 => { let _a = G(77); }
        6 => { let _a = G(77); fail(); }
        7 => { let f = || { let _g = G(7); fail(); }; f(); }
        8 => dispatch(&G(4)),
        9 => { let _v = vec![G(4), G(77), G(6)]; }
        10 => std::process::exit(17),
        11 => { let _a = Pair { a: G(77), b: G(6) }; }
        12 => { let _s = String::from("alive"); panic!("number {}", n); }
        13 => { let v = vec![G(4), G(5), G(6)]; v.into_iter().for_each(|x| { if x.0 == 5 { fail(); } }); }
        14 => { let x = n as u8; println!("{}", x + 250); }
        15 => { let a = G(n as i32); let b = G(38); let _ = (a, b, fail()); }
        16 => { let mut v = vec![G(3)]; change(&mut v); }
        17 => { let _v = [G(4), G(77), G(7), G(8), G(9)]; }
        18 => { let a = G(n as i32); moved(a); }
        19 => { let _x = G(n as i32 + 4); let _y = G(n as i32 + 5); middle(n); }
        20 => { let _w = Wrapped { x: G(4), y: G(5) }; }
        21 => { let _a = G(n as i32 + 9); let _b = G(n as i32 + 10); let v = vec![0, 1]; println!("{}", v[n]); }
        22 => { let _v = vec![G(4), G(5), fail()]; }
        23 => { let mut a = G(77); a = G(4); }
        24 => { let _x = pending(); }
        _ => {}
    }
}
"#;

#[test]
fn panic_cleanup() {
    let dir = std::env::temp_dir().join(format!("pon-unwind-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("main.rs"), CASES).unwrap();
    let linux = cfg!(target_os = "linux");
    let guard = dir.join(if linux { "guard.so" } else { "guard.dylib" });
    let note = dir.join("blocks");
    if cfg!(unix) {
        fs::write(dir.join("guard.c"), include_str!("../../pon_fuzz/src/guard.c")).unwrap();
        let build = Command::new("clang").current_dir(&dir).arg("-O2")
            .args(if linux { &["-shared", "-fPIC"][..] } else { &["-dynamiclib"][..] })
            .args(["guard.c", "-o"]).arg(&guard).output().unwrap();
        assert!(build.status.success(), "{}", String::from_utf8_lossy(&build.stderr));
    }
    for release in [false, true] {
        let mut rust = Command::new("rustc");
        rust.args(["--edition=2024", "-Awarnings"]);
        let mut pon = Command::new(env!("CARGO_BIN_EXE_pon"));
        pon.env("PON_TEST_UNWIND", "1").args(["build", "--no-daemon"]);
        let mut auto = Command::new(env!("CARGO_BIN_EXE_pon"));
        auto.args(["build", "--no-daemon"]);
        if release { rust.arg("-O"); pon.arg("--release"); auto.arg("--release"); }
        for (mut cmd, exe) in [(rust, "rust"), (pon, "pon"), (auto, "auto")] {
            let build = cmd.current_dir(&dir).args(["main.rs", "-o"]).arg(format!("{exe}{}", std::env::consts::EXE_SUFFIX)).output().unwrap();
            assert!(build.status.success(), "{exe}: {}", String::from_utf8_lossy(&build.stderr));
        }
        let mut memory = Command::new(env!("CARGO_BIN_EXE_pon"));
        memory.current_dir(&dir).env("PON_TEST_UNWIND", "1").args(["run", "--no-daemon"]);
        if release { memory.arg("--release"); }
        let recursive = memory.args(["main.rs", "--", "19"]).output().unwrap();
        for i in 0..=24 {
            let run = |exe: &str| Command::new(dir.join(format!("{exe}{}", std::env::consts::EXE_SUFFIX))).arg(i.to_string()).output().unwrap();
            let (a, b) = (run("rust"), run("pon"));
            let normal = run("auto");
            assert_eq!(normal.status, a.status, "{release} {i}: {}", String::from_utf8_lossy(&normal.stderr));
            assert_eq!(normal.stdout, a.stdout, "{release} {i}");
            if i == 6 {
                assert!(String::from_utf8_lossy(&normal.stderr).contains("panic in a destructor during cleanup\nthread caused non-unwinding panic. aborting."));
            }
            if i == 19 {
                assert_eq!(recursive.status, a.status, "{}", String::from_utf8_lossy(&recursive.stderr));
                assert_eq!(recursive.stdout, a.stdout);
            }
            if cfg!(unix) {
                let watched = Command::new(dir.join("pon")).arg(i.to_string())
                    .env("PON_SYSTEM_MALLOC", "1").env(if linux { "LD_PRELOAD" } else { "DYLD_INSERT_LIBRARIES" }, &guard).env("PON_GUARD", &note).output().unwrap();
                assert_eq!(watched.status, b.status, "{release} {i}: {}", String::from_utf8_lossy(&watched.stderr));
                assert_eq!(watched.stdout, b.stdout, "{release} {i}");
                // abort skips process exit handlers, including the guard report.
                if i != 6 {
                    let report = fs::read_to_string(&note).unwrap();
                    assert!(report.starts_with("0 0 "), "{release} {i}: {report}");
                    fs::remove_file(&note).unwrap();
                }
            }
            assert_eq!(a.status, b.status, "{release} {i}: {}", String::from_utf8_lossy(&b.stderr));
            assert_eq!(String::from_utf8_lossy(&a.stdout), String::from_utf8_lossy(&b.stdout), "{release} {i}");
        }
    }
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn automatic_cleanup_uses_expanded_impls() {
    let dir = std::env::temp_dir().join(format!("pon-policy-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    for (source, needed) in [
        (r#"enum Command { Run } fn main() { let scope = "BufWriter"; println!("{}", scope); } // thread::spawn"#, false),
        ("enum Op { Drop } fn main() { let x = String::from(\"x\"); println!(\"{}\", x); }", false),
        ("struct G; impl Drop for G { fn drop(&mut self) { println!(\"dropped\"); } } fn main() { let _g = G; panic!(\"failure\"); }", true),
    ] {
        fs::write(dir.join("main.rs"), source).unwrap();
        for release in [false, true] {
            let output = dir.join(format!("out{}", std::env::consts::EXE_SUFFIX));
            let build = |mode: &str| {
                let mut c = Command::new(env!("CARGO_BIN_EXE_pon"));
                c.current_dir(&dir).env("PON_TEST_UNWIND", mode).args(["build", "--no-daemon"]);
                if release { c.arg("--release"); }
                let r = c.args(["main.rs", "-o"]).arg(&output).output().unwrap();
                assert!(r.status.success(), "{}", String::from_utf8_lossy(&r.stderr));
                fs::read(&output).unwrap()
            };
            let expected = build(if needed { "1" } else { "0" });
            assert!(build("auto") == expected, "release={release} needed={needed}");
            if needed {
                let out = Command::new(&output).output().unwrap();
                assert_eq!(out.status.code(), Some(101));
                assert_eq!(out.stdout, b"dropped\n");
            }
        }
    }
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn thread_boundaries() {
    let dir = std::env::temp_dir().join(format!("pon-thread-boundaries-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    for (src, expected) in [
        (r#"
use std::panic::{catch_unwind, panic_any, resume_unwind, AssertUnwindSafe};
fn main() {
    let mut i = 0;
    let failure = catch_unwind(AssertUnwindSafe(|| { i = 21; panic_any(42u32); }));
    println!("{} {:?}", i, failure.unwrap_err().downcast_ref::<u32>());
    let failure = catch_unwind(|| {
        let payload = catch_unwind(|| panic!("message")).unwrap_err();
        resume_unwind(payload);
    });
    println!("{:?}", failure.unwrap_err().downcast_ref::<&str>());
}
"#, "21 Some(42)\nSome(\"message\")\n"),
        (r#"
fn main() {
    let data = vec![1, 2, 3];
    let mut out = 0;
    std::thread::scope(|s| {
        let h = s.spawn(|| data[1]);
        s.spawn(|| { out = 9; });
        println!("{}", h.join().unwrap());
    });
    println!("{}", out);
}
"#, "2\n9\n"),
        (r#"
use std::cell::Cell;
struct Mark(i32);
impl Drop for Mark { fn drop(&mut self) { println!("drop {}", self.0); } }
thread_local! {
    static X: Cell<u32> = const { Cell::new(5) };
    static A: Mark = Mark(1);
    static B: Mark = Mark(2);
}
fn main() {
    A.with(|_| ());
    X.set(8);
    std::thread::spawn(|| {
        println!("{} {}", X.replace(10), X.take());
        A.with(|_| ());
        B.with(|_| ());
    }).join().unwrap();
    println!("{}", X.get());
}
"#, "5 10\ndrop 2\ndrop 1\n8\ndrop 1\n"),
    ] {
        fs::write(dir.join("main.rs"), src).unwrap();
        for release in [false, true] {
            let mut cmd = Command::new(env!("CARGO_BIN_EXE_pon"));
            cmd.current_dir(&dir).args(["run", "--no-daemon"]);
            if release { cmd.arg("--release"); }
            let r = cmd.arg("main.rs").output().unwrap();
            assert!(r.status.success(), "{}", String::from_utf8_lossy(&r.stderr));
            assert_eq!(String::from_utf8_lossy(&r.stdout), expected);
        }
    }
    for src in [
        r#"fn main() { let mut x = 0; let _ = std::panic::catch_unwind(|| x += 1); }"#,
        r#"fn main() { let mut x = 0; std::thread::scope(|s| { s.spawn(|| x += 1); s.spawn(|| x += 1); }); }"#,
        r#"fn main() { std::thread::scope(|s| { let x = String::from("hi"); s.spawn(|| println!("{}", x)); }); }"#,
        r#"fn main() { let mut v = 0; std::thread::scope(|s| { for _ in 0..2 { s.spawn(|| v += 1); } }); }"#,
        r#"fn main() { let mut v = 0; std::thread::scope(|s| { for _ in 0..2 { std::thread::Builder::new().spawn_scoped(s, || v += 1).unwrap(); } }); }"#,
        r#"fn start<'s, 'a>(s: &'s std::thread::Scope<'s, '_>, v: &'a Vec<i32>) { s.spawn(move || v.len()); } fn main() {}"#,
        r#"fn main() { let mut v = 0; std::thread::scope(|s| { let mut start = || { s.spawn(|| v += 1); }; start(); start(); }); }"#,
        r#"fn main() { let h = std::thread::scope(|s| s.spawn(|| 4)); println!("{:?}", h.join()); }"#,
    ] {
        fs::write(dir.join("main.rs"), src).unwrap();
        let r = Command::new(env!("CARGO_BIN_EXE_pon")).current_dir(&dir)
            .args(["check", "--no-daemon", "main.rs"]).output().unwrap();
        assert!(!r.status.success() && String::from_utf8_lossy(&r.stderr).contains("error["), "{src}");
    }
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn panics_while_partly_moved() {
    let dir = std::env::temp_dir().join(format!("pon-moved-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("main.rs"), include_str!("collections/moved_panics.rs")).unwrap();
    let pon = env!("CARGO_BIN_EXE_pon");
    for (what, args) in [("rustc", &["--edition=2024", "-Awarnings"][..]), (pon, &["build", "--no-daemon"]), (pon, &["build", "--no-daemon", "--release"])] {
        let exe = format!("exe{}{}", args.len() + (what == pon) as usize, std::env::consts::EXE_SUFFIX);
        let build = Command::new(what).current_dir(&dir).args(args).args(["main.rs", "-o", &exe]).output().unwrap();
        assert!(build.status.success(), "{}", String::from_utf8_lossy(&build.stderr));
    }
    for i in 0..33 {
        let run = |exe: &str| Command::new(dir.join(format!("{exe}{}", std::env::consts::EXE_SUFFIX))).arg(i.to_string()).output().unwrap();
        let want = run("exe2");
        for exe in ["exe3", "exe4"] {
            let got = run(exe);
            assert_eq!(String::from_utf8_lossy(&got.stdout), String::from_utf8_lossy(&want.stdout), "{exe} {i}");
            assert_eq!(got.status, want.status, "{exe} {i}");
        }
    }
    fs::remove_dir_all(dir).unwrap();
}

/// A destructor of a thread's own values ends the program, or waits for a thread that does. The answers are those of rustc
/// on a Mac; on Linux its library waits for ever in some of these cases.
#[cfg(unix)]
#[test]
fn exits_from_destructors() {
    use std::{process::Stdio, time::{Duration, Instant}};
    let dir = std::env::temp_dir().join(format!("pon-ends-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("main.rs"), include_str!("collections/exits_from_destructors.rs")).unwrap();
    for release in [false, true] {
        let mut build = Command::new(env!("CARGO_BIN_EXE_pon"));
        build.current_dir(&dir).args(["build", "--no-daemon", "main.rs", "-o", "exe"]);
        if release { build.arg("--release"); }
        let build = build.output().unwrap();
        assert!(build.status.success(), "{}", String::from_utf8_lossy(&build.stderr));
        for (i, (code, says)) in [(33, "main d3"), (7, "main d2 d1"), (7, "worker d2 d1"), (7, "worker d1"), (5, "main d2 d4 inner d0")].into_iter().enumerate() {
            let mut run = Command::new(dir.join("exe")).arg(i.to_string()).stdout(Stdio::piped()).spawn().unwrap();
            let began = Instant::now();
            while run.try_wait().unwrap().is_none() {
                if began.elapsed() > Duration::from_secs(60) { run.kill().unwrap(); panic!("{release} {i} has no end"); }
                std::thread::sleep(Duration::from_millis(5));
            }
            let run = run.wait_with_output().unwrap();
            assert_eq!(run.status.code(), Some(code), "{release} {i}");
            assert_eq!(String::from_utf8_lossy(&run.stdout).split_whitespace().collect::<Vec<_>>().join(" "), says, "{release} {i}");
        }
    }
    fs::remove_dir_all(dir).unwrap();
}
