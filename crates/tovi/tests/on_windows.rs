//! The `tovi` command on Windows itself. `tools/windows.py native` runs many programs there.
#![cfg(windows)]
use std::ffi::OsString;
use std::io::{BufRead, BufReader, Write};
use std::os::windows::ffi::OsStringExt;
use std::os::windows::io::AsRawHandle;
use std::os::windows::process::CommandExt;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

/// Has a background process of its own, which has a copy of `tovi` with a name of its own if there are such.
struct Folder(PathBuf);
impl Folder {
    fn new(name: &str) -> Folder {
        let f = std::env::temp_dir().join(format!("tovi-test-{name}-{}", std::process::id()));
        std::fs::create_dir_all(f.join("temp")).unwrap();
        Folder(f)
    }
    fn put(&self, name: &str, text: &str) { std::fs::write(self.0.join(name), text).unwrap(); }
    fn command(&self) -> Command {
        let own = self.0.join(self.own_name());
        let mut c = Command::new(if own.exists() { own.as_path() } else { env!("CARGO_BIN_EXE_tovi").as_ref() });
        // The time is only for the case that a test is killed.
        c.current_dir(&self.0).env("TMP", self.0.join("temp")).env("TOVI_SOCKET_DIR", &self.0).env("TOVI_IDLE_MS", "60000")
            .stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
        c
    }
    fn once(&self, args: &[&str], stdin: &str) -> Res {
        let mut c = self.command().args(args).stdin(Stdio::piped()).spawn().unwrap();
        // One that ends early does not read it.
        let _ = c.stdin.take().unwrap().write_all(stdin.as_bytes());
        result(c)
    }
    /// Exit code, stdout and stderr, which are the same with and without the background process.
    fn tovi(&self, args: &[&str], stdin: &str) -> Res {
        let r = self.once(args, stdin);
        // The time that a test took is there.
        if !(args[0] == "test" && args.contains(&"--json")) {
            assert_eq!(r, self.once(&[&args[..1], &["--no-daemon"], &args[1..]].concat(), stdin), "{args:?}");
        }
        r
    }

    fn own_name(&self) -> String { format!("{}.exe", self.0.file_name().unwrap().to_str().unwrap()) }
    fn with_own_tovi(name: &str) -> Folder {
        let f = Folder::new(name);
        std::fs::copy(env!("CARGO_BIN_EXE_tovi"), f.0.join(f.own_name())).unwrap();
        f
    }
    /// How many processes of our copy there are.
    fn processes(&self) -> usize {
        let o = Command::new("tasklist").args(["/FO", "CSV", "/NH", "/FI", &format!("IMAGENAME eq {}", self.own_name())]).output().unwrap();
        String::from_utf8_lossy(&o.stdout).matches(&self.own_name()).count()
    }
    /// All but the command `not`.
    fn kill(&self, not: Option<&Child>) {
        let not = format!("PID ne {}", not.map_or(0, |c| c.id()));
        Command::new("taskkill").args(["/F", "/FI", &not, "/IM", &self.own_name()]).output().unwrap();
    }
    /// Programs that run, as files.
    fn programs(&self) -> usize {
        let folders = std::fs::read_dir(self.0.join("temp")).unwrap().flatten();
        folders.map(|f| std::fs::read_dir(f.path()).map_or(0, |d| d.count())).sum()
    }
    fn in_background(&self, args: &[&str]) -> Res {
        let r = self.once(&[args, &["--time"]].concat(), "");
        assert!(r.2.contains("(background process)"), "{r:?}");
        r
    }
}
impl Drop for Folder {
    fn drop(&mut self) {
        let r = self.once(&["stop"], "");
        let left = std::fs::read_dir(self.0.join("temp")).unwrap().count();
        let removed = std::fs::remove_dir_all(&self.0);
        if !std::thread::panicking() {
            assert!(r.0 == 0 && left == 0 && removed.is_ok(), "{r:?}, {left} files left behind, {removed:?}");
        }
    }
}
type Res = (i32, String, String);
fn result(c: Child) -> Res {
    let o = c.wait_with_output().unwrap();
    (o.status.code().unwrap(), String::from_utf8(o.stdout).unwrap(), String::from_utf8(o.stderr).unwrap())
}
fn until(what: &str, mut f: impl FnMut() -> bool) {
    let start = Instant::now();
    while !f() {
        assert!(start.elapsed() < Duration::from_secs(20), "waited too long for {what}");
        std::thread::sleep(Duration::from_millis(10));
    }
}

const HELLO: &str = "fn greet() {\n    println!(\"hello\");\n}\n\nfn main() {\n    greet();\n}\n";
const INTERRUPTED: &str = "the background process stopped while tests were running, so there is no result; run it again";
const SKIPPED: &str = "ok: 0 passed, 0 failed, 1 skipped (passed before, nothing they use changed)\n";
const FOREVER: &str = "#[test]\nfn t() {\n    loop { std::thread::sleep(std::time::Duration::from_millis(5)); }\n}\n";

#[test]
fn only_what_changed_is_compiled_again() {
    let f = Folder::new("changes");
    f.put("a.tovi", HELLO);
    f.in_background(&["run", "a.tovi"]);
    let r = f.in_background(&["run", "a.tovi"]);
    assert!(r.1 == "hello\n" && r.2.contains("(0 of 2 functions)"), "{r:?}");
    for i in 0..30 {
        f.put("a.tovi", &HELLO.replace("hello", &format!("hello {i}")));
        let r = f.in_background(&["run", "a.tovi"]);
        assert!(r.1 == format!("hello {i}\n") && r.2.contains("(1 of 2 functions)"), "{r:?}");
    }
    // Another file of the same name, and the same file by other names
    std::fs::create_dir(f.0.join("b")).unwrap();
    f.put("b/a.tovi", &HELLO.replace("hello", "other"));
    assert_eq!(f.tovi(&["run", "b/a.tovi"], "").1, "other\n");
    assert_eq!(f.tovi(&["run", r"b\..\A.tovi"], "").1, "hello 29\n");
    assert!(f.in_background(&["run", r".\b\..\a.tovi"]).2.contains("(0 of 2 functions)"));
    // Tests that passed are not run again, until something that they use changes.
    let tests = "fn two() -> i32 { 2 }\n#[test]\nfn a() { assert_eq!(two(), 2); }\n#[test]\nfn b() {}\n";
    f.put("t.tovi", tests);
    assert_eq!(f.once(&["test", "t.tovi"], "").1, "ok: 2 passed, 0 failed\n");
    assert_eq!(f.once(&["test", "t.tovi"], "").1, "ok: 0 passed, 0 failed, 2 skipped (passed before, nothing they use changed)\n");
    f.put("t.tovi", &tests.replace("{ 2 }", "{ 3 }"));
    let r = f.once(&["test", "t.tovi"], "");
    assert!(r.0 == 1 && r.1.contains("FAILED a at t.tovi:3") && r.1.ends_with("FAILED: 0 passed, 1 failed, 1 skipped (passed before, nothing they use changed)\n"), "{r:?}");
}

/// The background process knows the folder of the file and the variables of each command.
#[test]
fn files_and_variables_are_taken_in() {
    let f = Folder::new("taken");
    std::fs::create_dir_all(f.0.join("in/deep")).unwrap();
    f.put("in/deep/x.txt", "one");
    f.put("in/a.tovi", "fn main() { println!(\"{} {} {:?}\", include_str!(\"deep/x.txt\"), env!(\"Tovi_Test_A\"), option_env!(\"TOVI_TEST_B\")); }\n");
    let with = |more: &str, a: &str| result(f.command().args(["run", "in/a.tovi", more]).env("TOVI_TEST_A", a).env_remove("TOVI_TEST_B").spawn().unwrap());
    for (more, says) in [("--time", "(background process)"), ("--no-daemon", "")] {
        for a in ["x", "é y", "x"] {
            let r = with(more, a);
            assert!(r.0 == 0 && r.1 == format!("one {a} None\n") && r.2.contains(says), "{r:?}");
        }
        f.put("in/deep/x.txt", "two");
        let r = with(more, "x");
        assert_eq!(r.1, "two x None\n", "{r:?}");
        f.put("in/deep/x.txt", "one");
    }
    let r = f.tovi(&["check", "in/a.tovi"], "");
    assert!(r.0 == 1 && r.2.contains("Tovi_Test_A"), "{r:?}");
    // Not only the letters of ASCII are the same in both cases.
    f.put("in/b.tovi", "fn main() { println!(\"{} {:?}\", env!(\"\u{fc}ber_\u{436}\"), option_env!(\"strasse_\u{df}\")); }\n");
    // A link: the files are those next to it, not where it leads to.
    f.put("in/deep/m.tovi", "fn main() { println!(\"{}\", include_str!(\"n.txt\")); }\n");
    f.put("in/deep/n.txt", "far");
    f.put("in/n.txt", "\u{feff}near");
    let linked = std::os::windows::fs::symlink_file("deep\\m.tovi", f.0.join("in/m.tovi")).is_ok();
    for more in ["--time", "--no-daemon"] {
        let r = result(f.command().args(["run", "in/b.tovi", more]).env("\u{dc}BER_\u{416}", "xy").env("STRASSE_SS", "no").spawn().unwrap());
        assert_eq!((r.0, &*r.1), (0, "xy None\n"), "{r:?}");
    }
    // Not everybody may make links.
    if linked { assert_eq!(f.tovi(&["run", "in/m.tovi"], "").1, "\u{feff}near\n") }
    assert_eq!(f.tovi(&["run", "in/deep/m.tovi"], "").1, "far\n");
    // No program runs before the variables are there.
    f.put("in/o.tovi", "fn main() { println!(\"{:?}\", option_env!(\"TOVI_TEST_A\")); }\n");
    for a in ["a", "b", "b", "a"] { assert_eq!(result(f.command().args(["run", "in/o.tovi"]).env("TOVI_TEST_A", a).spawn().unwrap()).1, format!("Some(\"{a}\")\n")) }
}

#[test]
fn commands_starting_together_share_one_background_process() {
    let f = Folder::with_own_tovi("together");
    for i in 0..12 { f.put(&format!("f{i}.tovi"), &HELLO.replace("hello", &format!("hello {i}"))); }
    for _ in 0..3 {
        std::thread::scope(|s| for i in 0..12 {
            let f = &f;
            s.spawn(move || assert_eq!(f.in_background(&["run", &format!("f{i}.tovi")]).1, format!("hello {i}\n")));
        });
    }
    until("the others to end", || f.processes() == 1);
    assert_eq!(f.once(&["stop"], "").1, "stopped 1 background process\n");
    assert_eq!(f.processes(), 0);
    assert_eq!(f.once(&["stop"], "").1, "no background process was running\n");
}

#[test]
fn a_killed_background_process_blocks_nobody() {
    let f = Folder::with_own_tovi("killed");
    f.put("a.tovi", HELLO);
    f.put("t.tovi", FOREVER);
    for _ in 0..3 {
        assert_eq!(f.in_background(&["run", "a.tovi"]).1, "hello\n");
        f.kill(None);
        until("it to die", || f.processes() == 0);
    }
    // While tests run: they end with it, and a new one takes over.
    f.in_background(&["check", "a.tovi"]);
    let c = f.command().args(["test", "t.tovi", "--timeout", "2"]).spawn().unwrap();
    until("the test to start", || f.programs() == 1);
    let Folder(root) = &f;
    let old = std::fs::read_dir(root.join("temp")).unwrap().next().unwrap().unwrap().path();
    f.kill(Some(&c));
    let r = result(c);
    assert!(r.0 == 2 && r.2.contains(INTERRUPTED), "{r:?}");
    until("the test to end", || std::fs::remove_dir_all(&old).is_ok() || !old.exists());
    assert_eq!(f.in_background(&["run", "a.tovi"]).1, "hello\n");
}

/// No program stays behind that was just being started. As it would hold its file, all of them can be removed.
#[test]
fn a_kill_at_any_time_leaves_no_program() {
    let f = Folder::with_own_tovi("anytime");
    f.put("a.tovi", HELLO);
    f.put("t.tovi", &(0..40).map(|i| FOREVER.replace("fn t()", &format!("fn t{i}()"))).collect::<String>());
    for i in 0..12 {
        f.in_background(&["check", "a.tovi"]);
        let c = f.command().args(["test", "t.tovi", "--timeout", "2"]).spawn().unwrap();
        until("the first one", || f.programs() > 0);
        std::thread::sleep(Duration::from_millis(i * 7));
        f.kill(Some(&c));
        let r = result(c);
        assert!(r.0 == 2 && r.2.contains(INTERRUPTED), "{r:?}");
        for d in std::fs::read_dir(f.0.join("temp")).unwrap().flatten() {
            let old = d.path();
            until("all of them to end", || std::fs::remove_dir_all(&old).is_ok() || !old.exists());
        }
    }
}

/// Tests that begin at the same time do not keep the output of each other open: the short ones are done while the long one runs.
#[test]
fn the_output_ends_while_another_test_runs() {
    let f = Folder::with_own_tovi("outputs");
    f.put("a.tovi", HELLO);
    f.in_background(&["check", "a.tovi"]);
    for i in 0..12 {
        // Another text each time, or nothing would run again.
        f.put("long.tovi", &format!("#[test]\nfn t() {{\n    std::thread::sleep(std::time::Duration::from_secs(15 + {i} % 2));\n    assert!({i} < 100);\n}}\n"));
        f.put("short.tovi", &(0..4).map(|n| format!("#[test]\nfn t{n}() {{\n    println!(\"{i}\");\n    assert!({i} < 100);\n}}\n")).collect::<String>());
        let mut long = f.command().args(["test", "long.tovi", "--timeout", "600"]).spawn().unwrap();
        std::thread::sleep(Duration::from_millis(i / 3));
        let short = result(f.command().args(["test", "short.tovi"]).spawn().unwrap());
        assert!(short.0 == 0 && long.try_wait().unwrap().is_none(), "{short:?}");
        long.kill().unwrap();
        long.wait().unwrap();
        until("the long one to end", || f.programs() == 0);
    }
}

/// Who has neither a console nor an input gets a program that has none either, and does not wait for keys that nobody can press.
#[test]
fn no_console_and_no_input() {
    #[link(name = "kernel32")]
    unsafe extern "system" { fn SetStdHandle(which: u32, h: *mut std::ffi::c_void) -> i32; }
    let f = Folder::new("nothing");
    f.put("a.tovi", "use std::io::Read;\nfn main() {\n    let mut s = String::new();\n    println!(\"{:?} {s:?}\", std::io::stdin().read_to_string(&mut s).is_ok());\n}\n");
    // SAFETY: the input of the tests is not used: every command here says what its own is.
    unsafe { SetStdHandle(-10i32 as u32, std::ptr::null_mut()); }
    const DETACHED: u32 = 8;
    for args in [&["run", "a.tovi"][..], &["run", "--no-daemon", "a.tovi"]] {
        let mut c = f.command().args(args).stdin(Stdio::inherit()).creation_flags(DETACHED).spawn().unwrap();
        let start = Instant::now();
        while c.try_wait().unwrap().is_none() && start.elapsed() < Duration::from_secs(20) { std::thread::sleep(Duration::from_millis(10)); }
        let _ = c.kill();
        assert_eq!(result(c), (0, "true \"\"\n".into(), String::new()), "{args:?}");
    }
}

/// Tests end with the command that asked for them. Nobody waits for the tests of others.
#[test]
fn a_command_that_is_killed_takes_its_tests_along() {
    let f = Folder::new("ended");
    f.put("a.tovi", HELLO);
    f.put("t.tovi", FOREVER);
    f.in_background(&["check", "a.tovi"]);
    let mut c = f.command().args(["test", "t.tovi", "--timeout", "600"]).spawn().unwrap();
    until("the test to start", || f.programs() == 1);
    let start = Instant::now();
    for _ in 0..5 { assert_eq!(f.in_background(&["run", "a.tovi"]).1, "hello\n"); }
    assert!(start.elapsed() < Duration::from_secs(10) && c.try_wait().unwrap().is_none() && f.programs() == 1);
    c.kill().unwrap();
    until("the test to end", || f.programs() == 0);
    // The same when it ends for `stop`.
    let c = f.command().args(["test", "t.tovi", "--timeout", "2", "--json"]).spawn().unwrap();
    until("the test to start", || f.programs() == 1);
    assert_eq!(f.once(&["stop"], "").1, "stopped 1 background process\n");
    let r = result(c);
    assert!(r.0 == 2 && r.1.contains(INTERRUPTED), "{r:?}");
    assert_eq!(f.programs(), 0);
}

#[test]
fn it_ends_by_itself_and_leaves_nothing() {
    let f = Folder::with_own_tovi("idle");
    f.put("a.tovi", HELLO);
    f.put("t.tovi", "#[test] fn t() {}");
    for args in [["run", "a.tovi"], ["test", "t.tovi"]] { assert_eq!(result(f.command().args(args).env("TOVI_IDLE_MS", "300").spawn().unwrap()).0, 0); }
    until("it to end", || f.processes() == 0);
    assert_eq!(std::fs::read_dir(f.0.join("temp")).unwrap().count(), 0);
    assert_eq!(f.in_background(&["run", "a.tovi"]).1, "hello\n");
}

#[test]
fn a_rebuilt_compiler_gets_its_own_background_process() {
    let f = Folder::with_own_tovi("rebuilt");
    f.put("a.tovi", HELLO);
    f.in_background(&["run", "a.tovi"]);
    let own = f.0.join(f.own_name());
    std::fs::rename(&own, f.0.join("old.exe")).unwrap();
    std::fs::copy(env!("CARGO_BIN_EXE_tovi"), &own).unwrap();
    let r = f.in_background(&["run", "a.tovi"]);
    assert!(r.1 == "hello\n" && r.2.contains("(2 of 2 functions)"), "{r:?}");
    assert_eq!(f.once(&["stop"], "").1, "stopped 2 background processes\n");
    // Nothing holds the files any more.
    std::fs::remove_file(f.0.join("old.exe")).unwrap();
    std::fs::remove_file(&own).unwrap();
}

/// The background process was started somewhere else, with other variables.
#[test]
fn tests_find_the_surroundings_of_the_command() {
    let f = Folder::new("home");
    std::fs::create_dir(f.0.join("in ü")).unwrap();
    f.put("in ü/here", "text");
    f.put("in ü/t.tovi", "#[test] fn t() { let n = std::env::vars_os().count(); assert_eq!(std::fs::read_to_string(\"here\").unwrap(), \"\", \"{:?} {n}\", std::env::var(\"CHECK_ME\")); }");
    f.in_background(&["check", "in ü/t.tovi"]);
    for value in ["one", "zwei ü"] {
        let test = |more: &[&str]| result(f.command().current_dir(f.0.join("in ü")).args(["test", "t.tovi"]).args(more).env("CHECK_ME", value).spawn().unwrap());
        let r = test(&[]);
        assert!(r.1.contains(&format!("Ok({value:?})")) && r.1.contains("left: \"text\""), "{r:?}");
        assert_eq!(r, test(&["--no-daemon"]));
    }
    // One that passed before
    f.put("in ü/t.tovi", "#[test]\nfn pure() { println!(\"é\"); }\n#[test]\nfn t() { assert_eq!(std::fs::read_to_string(\"here\").unwrap(), std::env::var(\"CHECK_ME\").unwrap()); }");
    let test = |value: &str| result(f.command().current_dir(f.0.join("in ü")).args(["test", "t.tovi"]).env("CHECK_ME", value).spawn().unwrap());
    assert_eq!(test("text").1, "ok: 2 passed, 0 failed\n");
    assert_eq!(test("text").1, "ok: 1 passed, 0 failed, 1 skipped (passed before, nothing they use changed)\n");
    assert_eq!(test("other").0, 1);
    f.put("in ü/here", "other");
    assert_eq!((test("other").0, test("text").0), (0, 1));
}

/// Each command has a new folder for its tests, in the place for temporary files that it has itself (xy32, xy34).
#[test]
fn tests_have_a_folder_of_their_own() {
    let f = Folder::new("folder");
    let (one, two) = (f.0.join("temp").join("one"), f.0.join("temp").join("two ü"));
    for d in [&one, &two] { std::fs::create_dir(d).unwrap(); }
    // The clean-up at the start leaves alone what others have there (xy28).
    let notes = f.0.join("temp").join("tovi-123456789-abcdef");
    std::fs::create_dir(&notes).unwrap();
    std::fs::write(notes.join("program_notes.exe"), "x").unwrap();
    f.put("t.tovi", r#"#[test]
fn t() {
    let exe = std::env::current_exe().unwrap();
    assert!(exe.starts_with(std::env::var("TMP").unwrap()), "{exe:?}");
    let own = exe.with_file_name("own");
    assert!(!own.exists());
    std::fs::write(own, "1").unwrap();
}
"#);
    f.in_background(&["check", "t.tovi"]);
    for temp in [&one, &one, &two, &one] {
        let r = result(f.command().args(["test", "t.tovi", "--time"]).env("TMP", temp).spawn().unwrap());
        assert!(r.0 == 0 && r.2.contains("(background process)"), "{r:?}");
        assert_eq!(std::fs::read_dir(temp).unwrap().count(), 0);
    }
    // One that does not exist, and what is there for every user then (xy36)
    f.put("u.tovi", "#[test]\nfn t() {\n    let exe = std::env::current_exe().unwrap();\n    assert!(exe.starts_with(std::env::var(\"LOCALAPPDATA\").unwrap()), \"{exe:?}\");\n}\n");
    std::fs::create_dir(two.join("Temp")).unwrap();
    for more in [&[][..], &["--no-daemon"]] {
        let r = result(f.command().args(["test", "u.tovi"]).args(more).env("TMP", one.join("no")).env("LOCALAPPDATA", &two).spawn().unwrap());
        assert_eq!(r.1, "ok: 1 passed, 0 failed\n");
    }
    std::thread::sleep(Duration::from_millis(300));
    assert!(notes.join("program_notes.exe").exists());
    for d in [one, two, notes] { std::fs::remove_dir_all(d).unwrap(); }
}

/// What a test may take and its attributes count too when it passed before (xy30, xy31).
#[test]
fn tests_that_passed_otherwise_run_again() {
    let f = Folder::new("passed");
    f.put("a.tovi", "#[test]\nfn a() { let mut i = 0u64; while i < 100_000_000 { i += 1; } assert_eq!(i, 100_000_000); }\n");
    assert_eq!(f.once(&["test", "a.tovi"], "").1, "ok: 1 passed, 0 failed\n");
    let r = f.once(&["test", "a.tovi", "--timeout", "0.001"], "");
    assert!(r.0 == 1 && r.1.contains("still running after 0.001 s"), "{r:?}");
    assert_eq!(f.once(&["test", "a.tovi", "--timeout", "11"], "").1, SKIPPED);
    let red = "#[test]\n#[should_panic(expected = \"red\")]\nfn a() { panic!(\"red\"); }\n";
    let slow = "#[test]\nfn slow() { std::fs::write(\"started\", \"1\").unwrap(); std::thread::sleep(std::time::Duration::from_millis(1500)); }\n";
    f.put("t.tovi", &format!("{red}{slow}"));
    let old = f.command().args(["test", "t.tovi"]).spawn().unwrap();
    until("the test to start", || f.0.join("started").exists());
    f.put("t.tovi", &red.replace("(expected = \"red\")", "(expected = \"bad\")"));
    assert_eq!(f.once(&["test", "t.tovi"], "").0, 1);
    assert_eq!(result(old).1, "ok: 2 passed, 0 failed\n");
    assert_eq!(f.once(&["test", "t.tovi"], "").0, 1);
}

/// Each has its own clock, which ends it and says how long it took (xy33, xy35, xy37).
/// Nothing ends them in time if everybody is late, but their time was over (xy38).
#[test]
fn a_test_that_ends_soon_after_its_time_is_too_slow() {
    let f = Folder::new("soon");
    for (ms, limit) in [(3, "0.001"), (13, "0.01")] {
        f.put("t.tovi", &(0..60).map(|i| format!("#[test]\nfn t{i}() {{\n    let start = std::time::Instant::now();\n    while start.elapsed().as_millis() < {ms} {{}}\n}}\n")).collect::<String>());
        let args = ["test", "t.tovi", "--timeout", limit];
        for (code, out, err) in [f.once(&args, ""), f.in_background(&args)] {
            assert!(code == 1 && out.contains("FAILED: 0 passed, 60 failed"), "{ms}: {out}{err}");
        }
    }
}

#[test]
fn the_time_of_a_test_goes_on_while_the_background_process_is_busy() {
    let f = Folder::new("busy");
    f.put("t.tovi", r#"use std::{fs::write, thread::sleep, time::Duration};
#[test]
fn slow() { write("started", "1").unwrap(); sleep(Duration::from_millis(1200)); write("done", "1").unwrap(); }
#[test]
fn quick() { sleep(Duration::from_millis(120)); }
"#);
    let many = |n: usize| (0..n).map(|i| format!("fn f{i}() -> i32 {{ {i} }}\n")).collect::<String>() + "fn main() {}\n";
    f.in_background(&["check", "t.tovi"]);
    // As much as takes long enough on this computer.
    let mut n = 50_000;
    loop {
        f.put("many.tovi", &many(n));
        let start = Instant::now();
        f.in_background(&["check", "many.tovi"]);
        if start.elapsed() > Duration::from_millis(1700) { break }
        n *= 2;
        assert!(n < 10_000_000);
    }
    f.put("many.tovi", &many(n + 1).replace("i32", "i64"));
    let c = f.command().args(["test", "t.tovi", "--timeout", "0.7", "--json"]).spawn().unwrap();
    until("the test to start", || f.0.join("started").exists());
    f.in_background(&["check", "many.tovi"]);
    let r = result(c);
    let line = |name: &str| r.1.lines().find(|l| l.contains(&format!("\"name\":\"{name}\""))).unwrap().to_string();
    let ms = |name: &str| line(name).split_once("\"ms\":").unwrap().1.split(',').next().unwrap().parse::<f64>().unwrap();
    assert!(r.0 == 1 && line("slow").contains("\"timed-out\"") && line("quick").contains("\"passed\""), "{r:?}");
    assert!((699.0..1200.0).contains(&ms("slow")) && (119.0..700.0).contains(&ms("quick")), "{r:?}");
    assert!(!f.0.join("done").exists());
}

#[test]
fn large_answers_and_many_files() {
    let f = Folder::new("large");
    f.put("a.tovi", HELLO);
    f.put("bad.tovi", &(0..20_000).map(|i| format!("fn f{i}() {{\n    1 + true;\n}}\n")).collect::<String>());
    let slow = f.command().args(["check", "bad.tovi", "--json"]).spawn().unwrap();
    // It does not get rid of its answer yet, as nobody reads.
    std::thread::sleep(Duration::from_millis(500));
    assert_eq!(f.in_background(&["run", "a.tovi"]).1, "hello\n");
    let r = result(slow);
    assert_eq!((r.0, r.1.lines().count()), (1, 20_000));
    for round in 0..2 {
        for i in 0..40 {
            let name = format!("f{i}.tovi");
            if round == 0 { f.put(&name, &HELLO.replace("hello", &name)); }
            assert_eq!(f.in_background(&["run", &name]).1, format!("{name}\n"));
        }
    }
    assert_eq!(f.once(&["stop"], "").1, "stopped 1 background process\n");
}

#[test]
fn run_and_build() {
    let f = Folder::new("run");
    f.put("a b.tovi", "use std::io::Read;\r\nfn main() {\r\n    let mut s = String::new();\r\n    std::io::stdin().read_to_string(&mut s).unwrap();\r\n    let args: Vec<_> = std::env::args().collect();\r\n    println!(\"{args:?} {s:?} é\");\r\n    std::process::exit(300 + args.len() as i32);\r\n}\r\n");
    let args = ["", "a b", "\"q\"", r"c:\x\", r"y z\", "ä漢", "\t", "--json"];
    let want = |first: &str| format!("{:?} \"in\\n\" é\n", [&[first][..], &args].concat());
    assert_eq!(f.tovi(&[&["run", "a b.tovi", "--"][..], &args].concat(), "in\n"), (309, want("a b.tovi"), String::new()));
    assert_eq!(f.tovi(&["build", "--release", "a b.tovi"], ""), (0, String::new(), "built a b.exe\n".into()));
    let o = Command::new(f.0.join("a b.exe")).stdin(Stdio::null()).output().unwrap();
    assert_eq!(o.status.code(), Some(301));
    let (code, _, err) = f.tovi(&["build", "a b.tovi", "-o", "A B.tovi"], "");
    assert!(code == 2 && err.contains("would replace the source"), "{err}");
    f.put("bad.tovi", "fn main() { let x: i32 = \"\"; }");
    let (code, out, _) = f.tovi(&["check", "--json", "bad.tovi"], "");
    assert!(code == 1 && out.starts_with("{\"type\":\"error\""), "{out}");
    let (code, _, err) = f.tovi(&["check", "none.tovi"], "");
    assert!(code == 2 && err.contains("os error 2"), "{err}");
}

/// Another file is not taken for one whose name is not Unicode. Arguments of the program may be anything.
#[test]
fn names_that_are_not_unicode() {
    let f = Folder::new("names");
    let odd = OsString::from_wide(&[b'x' as u16, 0xD800, b'.' as u16, b'r' as u16, b's' as u16]);
    std::fs::write(f.0.join(&odd), "fn main() { println!(\"first\"); }").unwrap();
    f.put("x\u{fffd}.rs", "fn main() { println!(\"second {:?}\", std::env::args_os().last()); }");
    let tovi = |args: &[&std::ffi::OsStr]| result(f.command().args(args).spawn().unwrap());
    for args in [&["run".as_ref(), &*odd][..], &["check".as_ref(), &odd], &["build".as_ref(), "-o".as_ref(), "--".as_ref(), &odd],
        &["build".as_ref(), "-o".as_ref(), "a".as_ref(), "-o".as_ref(), "--".as_ref(), &odd], &["build".as_ref(), &odd, "--".as_ref()]] {
        let (code, out, err) = tovi(args);
        assert!(code == 2 && out.is_empty() && err.contains("not valid Unicode"), "{code} {out} {err}");
    }
    let (code, out, err) = tovi(&["build".as_ref(), "-o".as_ref(), "--".as_ref(), "--json".as_ref(), &odd]);
    assert!(code == 2 && out.starts_with("{") && out.contains("not valid Unicode") && err.is_empty(), "{code} {out} {err}");
    assert_eq!(tovi(&["run".as_ref(), "x\u{fffd}.rs".as_ref(), "--".as_ref(), &odd]), (0, "second Some(\"x\\u{d800}.rs\")\n".into(), String::new()));
    // The output may have any name, and the last one counts.
    let out = OsString::from_wide(&[b'y' as u16, 0xDC00, b'.' as u16, b'e' as u16, b'x' as u16, b'e' as u16]);
    assert_eq!(tovi(&["build".as_ref(), "-o".as_ref(), &odd, "x\u{fffd}.rs".as_ref(), "-o".as_ref(), &out]).0, 0);
    assert_eq!(std::fs::read(f.0.join(&odd)).unwrap(), b"fn main() { println!(\"first\"); }");
    assert!(!f.0.join("y\u{fffd}.exe").exists());
    assert!(Command::new(f.0.join(&out)).output().unwrap().stdout.starts_with(b"second Some("));
}

/// Somebody who waits until all in the job of a command have ended does not wait for a background process.
#[test]
fn a_job_that_somebody_waits_for() {
    type Handle = *mut std::ffi::c_void;
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn CreateJobObjectW(sec: Handle, name: *const u16) -> Handle;
        fn AssignProcessToJobObject(job: Handle, process: Handle) -> i32;
        fn QueryInformationJobObject(job: Handle, class: i32, info: *mut u32, len: u32, needed: *mut u32) -> i32;
    }
    let f = Folder::with_own_tovi("job");
    f.put("a.tovi", HELLO);
    f.put("go.cmd", &format!("@set /p x=\r\n@{} run a.tovi --time\r\n", f.own_name()));
    let tovi = f.command();
    let mut c = Command::new("cmd").args(["/c", "go.cmd"]).current_dir(&f.0).envs(tovi.get_envs().filter_map(|(k, v)| Some((k, v?))))
        .stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
    // SAFETY: the handles are open.
    let job = unsafe { let job = CreateJobObjectW(std::ptr::null_mut(), std::ptr::null()); assert!(AssignProcessToJobObject(job, c.as_raw_handle()) != 0); job };
    c.stdin.take().unwrap().write_all(b"\r\n").unwrap();
    let r = result(c);
    assert!(r.1 == "hello\n" && r.2.contains("may wait for it"), "{r:?}");
    until("the end of all in the job", || {
        let mut n = [0u32; 12];
        // SAFETY: JobObjectBasicAccountingInformation has this size.
        assert!(unsafe { QueryInformationJobObject(job, 1, n.as_mut_ptr(), 48, std::ptr::null_mut()) } != 0);
        n[10] == 0
    });
    assert_eq!(f.processes(), 0);
}

/// A program that starts many others does not collect handles.
#[test]
fn handles_are_given_back() {
    #[link(name = "kernel32")]
    unsafe extern "system" { fn GetProcessHandleCount(process: *mut std::ffi::c_void, n: *mut u32) -> i32; }
    let f = Folder::new("handles");
    f.put("h.rs", r#"
use std::io::{Read, Write};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};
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
    assert_eq!(f.tovi(&["build", "h.rs"], "").0, 0);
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
    f.put("panic.tovi", "fn main() { let v = vec![1]; println!(\"{}\", v[v.len()]); }");
    let (code, _, err) = f.tovi(&["run", "panic.tovi"], "");
    assert!(code == 101 && err.contains("panicked at panic.tovi:1:46:\nindex out of bounds: the len is 1 but the index is 1"), "{err}");
    f.put("deep.tovi", "fn f(n: u64) -> u64 { let a = [n; 99]; if n == 0 { 0 } else { f(n - 1) + a[(n % 99) as usize] } } fn main() { println!(\"{}\", f(1 << 40)); }");
    let (code, out, err) = f.tovi(&["run", "deep.tovi"], "");
    assert!(code as u32 == 0xC000_00FD && out.is_empty() && err.contains("stack overflow"), "{code:#x} {out} {err}");
    // Nothing went wrong here: only the number is that of an exception.
    f.put("own.tovi", "fn main() { std::process::exit(-1073741819); }");
    assert_eq!(f.tovi(&["run", "own.tovi"], ""), (0xC000_0005u32 as i32, String::new(), "tovi: the program ended with exit code 0xc0000005, which stands for an exception\n".into()));
}

#[test]
fn tests_of_programs() {
    let f = Folder::new("tests");
    f.put("t.tovi", r#"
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
    let (code, out, err) = f.tovi(&["test", "--timeout", "3", "t.tovi"], "");
    assert_eq!((code, &err[..]), (1, ""));
    for text in ["FAILED: 3 passed, 7 failed, 1 ignored\n", "FAILED wrong at t.tovi:4: panicked\n", "    out é\n", "left: 2", "FAILED calm at t.tovi:6: it did not panic",
        "FAILED other at t.tovi:7: panicked, but without \"blue\" in the message", "FAILED exits at t.tovi:8: exit code 5\n", "FAILED aborts at t.tovi:9: exit code 0xc0000409, which `abort` gives\n",
        "FAILED endless at t.tovi:10: still running after 3 s", "FAILED loud at t.tovi:11: panicked\n", "bytes left out", "after all"] {
        assert!(out.contains(text), "{text}\n{out}");
    }
    assert!(!out.contains("quiet"));
    // Many at a time
    f.put("many.tovi", &(0..200).map(|n| format!("#[test] fn t{n}() {{ assert!({n} != 150, \"no {n}\"); }}\n")).collect::<String>());
    let (code, out, _) = f.tovi(&["test", "--json", "many.tovi"], "");
    assert!(code == 1 && out.contains("{\"type\":\"summary\",\"passed\":199,\"failed\":1,"), "{out}");
}
