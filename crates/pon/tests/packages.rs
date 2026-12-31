//! Packages with a `Cargo.toml`: `pon` in a folder does what `cargo` does there. See packages.txt.
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

struct Env { root: PathBuf }
impl Env {
    fn new(name: &str) -> Env {
        // The full name of a folder on Windows begins with `\\?\`, where no program can start.
        let temp = std::env::temp_dir();
        let root = if cfg!(windows) { temp } else { temp.canonicalize().unwrap() }.join(format!("pon-packages-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        Env { root }
    }
    fn pon(&self, folder: &Path, args: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_pon")).args(args).current_dir(folder).stdin(Stdio::null()).env("PON_SOCKET_DIR", self.root.join("s")).output().unwrap()
    }
    fn cargo(&self, folder: &Path, args: &[&str]) -> Output {
        let mut c = Command::new(std::env::var_os("CARGO").unwrap_or("cargo".into()));
        // What the cargo that runs this says of its own package is not for that one.
        for (name, _) in std::env::vars_os() { if name.to_string_lossy().starts_with("CARGO") { c.env_remove(name); } }
        c.args(args).current_dir(folder).stdin(Stdio::null()).env("CARGO_TARGET_DIR", self.root.join("target")).env("CARGO_NET_OFFLINE", "true").env("RUSTFLAGS", "-Awarnings").output().unwrap()
    }
}
impl Drop for Env {
    fn drop(&mut self) {
        let _ = self.pon(&self.root, &["stop"]);
        let _ = std::fs::remove_dir_all(&self.root);
    }
}
fn text(b: &[u8]) -> String { String::from_utf8_lossy(b).replace("\r\n", "\n") }
/// The words of a command, where some stand in quotes.
fn words(s: &str) -> Vec<&str> { s.split_whitespace().map(|w| w.trim_matches('"')).collect() }

/// What each test did, by its name. Several programs may have one of the same name.
fn of_cargo(out: &str) -> BTreeMap<(String, String), usize> {
    let mut all = BTreeMap::new();
    for l in out.lines() {
        let Some((name, how)) = l.strip_prefix("test ").and_then(|l| l.split_once(" ... ")) else { continue };
        let name = name.strip_suffix(" - should panic").unwrap_or(name);
        let how = match how.split([',', ' ']).next().unwrap() { "ok" => "passed", "FAILED" => "failed", h => h };
        *all.entry((name.to_string(), how.to_string())).or_default() += 1;
    }
    all
}
fn of_pon(out: &str) -> BTreeMap<(String, String), usize> {
    let mut all = BTreeMap::new();
    for l in out.lines().filter(|l| l.starts_with("{\"type\":\"test\"")) {
        let field = |name: &str| l.split_once(&format!("\"{name}\":\"")).unwrap().1.split('"').next().unwrap().to_string();
        *all.entry((field("name"), field("status"))).or_default() += 1;
    }
    all
}

/// In two parts, which run at the same time.
#[test]
fn packages_agree_with_cargo() { agree("a", 0) }
#[test]
fn more_packages_agree_with_cargo() { agree("b", 1) }
fn agree(name: &str, part: usize) {
    let e = Env::new(name);
    let mut wrong = vec![];
    for (n, case) in include_str!("packages.txt").split("//### ").skip(1).enumerate().filter(|c| c.0 % 2 == part) {
        let (files, commands) = case.split_at(case.find("\n//$ ").expect("a command"));
        let (title, files) = files.split_once('\n').unwrap();
        let root = e.root.join(n.to_string());
        for f in files.split("//## ").skip(1) {
            let (name, text) = f.split_once('\n').unwrap();
            std::fs::create_dir_all(root.join(name).parent().unwrap()).unwrap();
            std::fs::write(root.join(name), text).unwrap();
        }
        for c in commands.lines().filter_map(|l| l.strip_prefix("//$ ")) {
            let (folder, args) = c.split_once(' ').unwrap();
            let (folder, args) = (root.join(folder), words(args));
            let (is, rest) = (args[0], &args[1..]);
            let to_cargo = if is == "stricter" { "check" } else { is };
            let mut all = vec![to_cargo, if is == "test" { "--no-fail-fast" } else { "-q" }];
            all.extend(rest);
            let theirs = e.cargo(&folder, &all);
            for mode in [&[][..], &["--no-daemon"]] {
                let mut all = vec![to_cargo];
                all.extend(mode);
                if is == "test" { all.push("--json") }
                all.extend(rest);
                let ours = e.pon(&folder, &all);
                let same = match is {
                    // Of a program that did not start there is an error of ours.
                    "run" => if text(&theirs.stderr).contains("error: ") && theirs.stdout.is_empty() && theirs.status.code() != Some(0) { matches!(ours.status.code(), Some(1 | 2)) && text(&ours.stderr).contains("error[") } else { ours.stdout == theirs.stdout && ours.status.code() == theirs.status.code() },
                    "test" => {
                        let (docs, tests): (BTreeMap<_, _>, BTreeMap<_, _>) = of_cargo(&text(&theirs.stdout)).into_iter().partition(|t| t.0.0.contains(" (line "));
                        let docs: usize = docs.iter().filter(|t| t.0.1 != "ignored").map(|t| t.1).sum();
                        let said = text(&ours.stdout).lines().find_map(|l| l.strip_prefix("{\"type\":\"note\",\"message\":\"")?.split(' ').next()?.parse().ok()).unwrap_or(0);
                        let failed = tests.keys().any(|t| t.1 == "failed");
                        // If one of them cannot be compiled, cargo runs none at all.
                        if tests.is_empty() && docs == 0 && !theirs.status.success() { matches!(ours.status.code(), Some(1 | 2)) } else { same_tests(&tests, &text(&ours.stdout)) && said == docs && ours.status.code() == Some(if failed { 101 } else { 0 }) }
                    }
                    "check" | "build" => ours.status.success() == theirs.status.success(),
                    "stricter" => theirs.status.success() && text(&ours.stderr).contains("error[unsupported]"),
                    _ => panic!("{is}?"),
                };
                if !same { wrong.push(format!("{title}: {c} {mode:?}\n--- cargo {:?}\n{}{}--- pon {:?}\n{}{}", theirs.status.code(), text(&theirs.stdout), text(&theirs.stderr), ours.status.code(), text(&ours.stdout), text(&ours.stderr))) }
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// The same tests, except that those which passed before and use nothing from outside are only counted.
fn same_tests(theirs: &BTreeMap<(String, String), usize>, out: &str) -> bool {
    let (ours, mut left) = (of_pon(out), theirs.clone());
    let skipped: usize = out.lines().filter_map(|l| l.split_once("\"skipped\":")?.1.split(',').next()?.parse::<usize>().ok()).sum();
    let known = ours.iter().all(|(t, n)| left.get_mut(t).is_some_and(|m| { let enough = *m >= *n; *m -= *n.min(m); enough }));
    known && left.values().sum::<usize>() == skipped && left.iter().all(|(t, n)| *n == 0 || t.1 == "passed")
}

/// See manifests.txt.
#[test]
fn manifests_agree_with_cargo() {
    let e = Env::new("m");
    let mut wrong = vec![];
    let named = |n: &str| format!("[package]\nname = \"{n}\"\nversion = \"0.1.0\"\nedition = \"2024\"\n");
    for (n, row) in include_str!("manifests.txt").lines().enumerate().filter(|r| !r.1.starts_with("//")) {
        let (how, rest) = row.split_once(' ').unwrap();
        let (of, said) = rest.split_once(' ').unwrap();
        let said = said.replace(" ;; ", "\n") + "\n";
        let l = named("l") + "[features]\nx = []\ny = []\n";
        let root = e.root.join(n.to_string());
        let files: &[(&str, String)] = &if of == "a" { vec![("", named("a") + &said), ("l", l)] } else { vec![("", said), ("a", named("a")), ("l", l.clone()), ("same", l)] };
        for (folder, manifest) in files {
            std::fs::create_dir_all(root.join(folder).join("src")).unwrap();
            std::fs::write(root.join(folder).join("Cargo.toml"), manifest).unwrap();
            let (file, text) = if manifest.contains("\"l\"\nversion") { ("src/lib.rs", "pub fn f() {}\n") } else { ("src/main.rs", "fn main() {}\n") };
            std::fs::write(root.join(folder).join(file), text).unwrap();
        }
        // It stands there to have the name of another one only where it is asked for.
        if of == "w" && !row.contains("same") { std::fs::remove_dir_all(root.join("same")).unwrap() }
        let (theirs, ours) = (e.cargo(&root, &["check", "-q"]), e.pon(&root, &["check", "--no-daemon"]));
        let said = text(&ours.stderr);
        let same = match how {
            "ok" => theirs.status.success() && ours.status.success(),
            "wrong" => !theirs.status.success() && matches!(ours.status.code(), Some(1 | 2)) && said.contains("error[") && !said.contains("error[unsupported]"),
            _ => theirs.status.success() && said.contains("error[unsupported]"),
        };
        if !same { wrong.push(format!("{row}\n--- cargo {:?}\n{}--- pon {:?}\n{said}", theirs.status.code(), text(&theirs.stderr), ours.status.code())) }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// Where `build` puts a program, what a change does, and that nothing else is written.
#[test]
fn build_and_changes() {
    let e = Env::new("c");
    let at = e.root.join("w");
    for (name, text) in [
        ("Cargo.toml", "[workspace]\nmembers = [\"app\", \"lib\"]\n"),
        ("app/Cargo.toml", "[package]\nname = \"app\"\nversion = \"0.1.0\"\nedition = \"2024\"\n[dependencies]\nlib = { path = \"../lib\" }\n"),
        ("app/src/main.rs", "fn main() { println!(\"{}\", lib::f(2)); }\n"),
        ("lib/Cargo.toml", "[package]\nname = \"lib\"\nversion = \"0.1.0\"\nedition = \"2024\"\n"),
        ("lib/src/lib.rs", "pub fn f(x: i32) -> i32 { x + 1 }\n"),
    ] {
        std::fs::create_dir_all(at.join(name).parent().unwrap()).unwrap();
        std::fs::write(at.join(name), text).unwrap();
    }
    let program = |how: &str| at.join("target/pon").join(how).join(if cfg!(windows) { "app.exe" } else { "app" });
    for (args, how) in [(&["build"][..], "debug"), (&["build", "--release"], "release")] {
        let r = e.pon(&at.join("app/src"), args);
        assert!(r.status.success(), "{}", text(&r.stderr));
        assert_eq!(text(&Command::new(program(how)).output().unwrap().stdout), "3\n");
    }
    let run = || { let r = e.pon(&at, &["run"]); (r.status.code(), text(&r.stdout), text(&r.stderr)) };
    assert_eq!(run().1, "3\n");
    std::fs::write(at.join("lib/src/lib.rs"), "pub fn f(x: i32) -> i32 { x + 10 }\n").unwrap();
    assert_eq!(run().1, "12\n");
    // An error in the other package is shown there, and once, though two need it.
    std::fs::write(at.join("lib/src/lib.rs"), "pub fn f(x: i32) -> i32 { y }\n").unwrap();
    let r = e.pon(&at, &["check"]);
    let said = text(&r.stderr);
    assert!(r.status.code() == Some(1) && said.matches("error[").count() == 1 && said.replace('\\', "/").contains(" --> lib/src/lib.rs:1:"), "{said}");
    std::fs::write(at.join("lib/src/lib.rs"), "fn f(x: i32) -> i32 { x }\n").unwrap();
    let r = run();
    assert!(r.0 == Some(1) && r.2.contains("error[private]") && r.2.replace('\\', "/").contains(" --> app/src/main.rs:1:"), "{r:?}");
    std::fs::write(at.join("lib/Cargo.toml"), "[package]\nname = \"lib\"\nversion = \"0.1.0\"\nedition = \"2024\"\nbuild = \"x.rs\"\n").unwrap();
    let r = run();
    assert!(r.0 == Some(2) && r.2.contains("error[unsupported]") && r.2.contains(" --> lib/Cargo.toml:5:"), "{r:?}");
    assert!(!at.join("Cargo.lock").exists());
}
