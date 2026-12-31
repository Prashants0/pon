//! Runs the real `pon` command against a background process of its own, in a
//! private socket directory that is stopped and checked at the end.
#![cfg(unix)]
use std::fs;
use std::io::{Read, Write};
use std::os::unix::fs::{MetadataExt, PermissionsExt};
use std::os::unix::net::UnixListener;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Output, Stdio};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant};
#[path = "../../pon_front/tests/common/kept.rs"]
mod kept;

struct Env { root: PathBuf, sockets: PathBuf, exe: PathBuf, idle_ms: u64 }

impl Env {
    fn new() -> Env {
        static N: AtomicU32 = AtomicU32::new(0);
        static ONCE: std::sync::Once = std::sync::Once::new();
        ONCE.call_once(keep_descriptors);
        let root = std::env::temp_dir().canonicalize().unwrap()
            .join(format!("pon-e2e-{}-{}", std::process::id(), N.fetch_add(1, Ordering::Relaxed)));
        fs::create_dir_all(root.join("work")).unwrap();
        // The idle limit is only a safety net, in case a test is killed.
        Env { sockets: root.join("s"), root, exe: env!("CARGO_BIN_EXE_pon").into(), idle_ms: 60_000 }
    }
    fn path(&self, name: &str) -> PathBuf { self.root.join("work").join(name) }
    fn write(&self, name: &str, text: &str) { fs::write(self.path(name), text).unwrap(); }
    fn cmd(&self, args: &str) -> Command {
        let mut c = Command::new(&self.exe);
        c.args(args.split(' ')).current_dir(self.root.join("work")).stdin(Stdio::null())
            .env("PON_SOCKET_DIR", &self.sockets).env("PON_IDLE_MS", self.idle_ms.to_string());
        c
    }
    fn pon(&self, args: &str) -> Res { finish(self.cmd(args).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap()) }
    /// Process ids of background processes that use our socket directory.
    /// Forked programs look the same but for their parent.
    fn daemons(&self) -> Vec<i32> {
        let all = pids(&["-f", &format!("__daemon {}", self.sockets.display())]);
        let kids: Vec<i32> = all.iter().flat_map(|p| pids(&["-P", &p.to_string()])).collect();
        all.into_iter().filter(|p| !kids.contains(p)).collect()
    }
    fn daemon(&self) -> i32 {
        // On a busy Mac, `pgrep` once found none of many: look again, and say what is known if there is really none.
        let mut d = self.daemons();
        for _ in 0..20 {
            if !d.is_empty() { break }
            std::thread::sleep(Duration::from_millis(50));
            d = self.daemons();
        }
        assert_eq!(d.len(), 1, "expected one background process; in its folder: {:?}; pon stop: {:?}", names(&self.sockets), self.pon("stop"));
        d[0]
    }
    /// The process id of the one program the background process is running.
    fn program(&self) -> i32 {
        let d = self.daemon().to_string();
        let mut found = 0;
        until("a program to start", || { let p = pids(&["-P", &d]); found = p.first().copied().unwrap_or(0); p.len() == 1 });
        found
    }
}
impl Drop for Env {
    fn drop(&mut self) {
        let _ = self.cmd("stop").stdout(Stdio::null()).status();
        let start = Instant::now();
        while !self.daemons().is_empty() && start.elapsed() < Duration::from_secs(3) { std::thread::sleep(Duration::from_millis(10)); }
        let left = self.daemons();
        for p in &left { kill("-KILL", *p); }
        for dir in [&self.root, &self.sockets] { let _ = fs::remove_dir_all(dir); }
        if !std::thread::panicking() { assert!(left.is_empty(), "background processes survived `pon stop`: {left:?}"); }
    }
}

/// Those that whoever started us left open go no further: a command that has some starts programs itself.
fn keep_descriptors() {
    unsafe extern "C" { fn fcntl(fd: i32, what: i32, ...) -> i32; }
    let open: Vec<i32> = names(Path::new("/dev/fd")).iter().filter_map(|n| n.parse().ok()).collect();
    // SAFETY: only the flag is set that they are closed in other programs, which all that std opens have anyway.
    for fd in open { if fd > 2 { unsafe { fcntl(fd, 2, 1); } } }
}

#[derive(Debug, PartialEq)]
struct Res { code: Option<i32>, out: String, err: String }

/// Collect the result, but give up after 30 seconds.
fn finish(mut c: Child) -> Res {
    let pid = c.id() as i32;
    let read = |s: Option<Box<dyn Read + Send>>| std::thread::spawn(move || {
        let mut t = vec![];
        if let Some(mut s) = s { s.read_to_end(&mut t).unwrap(); }
        String::from_utf8(t).unwrap()
    });
    let out = read(c.stdout.take().map(|s| Box::new(s) as _));
    let err = read(c.stderr.take().map(|s| Box::new(s) as _));
    let start = Instant::now();
    let code = loop {
        if let Some(s) = c.try_wait().unwrap() { break s.code(); }
        if start.elapsed() > Duration::from_secs(30) { kill("-KILL", pid); c.wait().unwrap(); panic!("a command hung"); }
        std::thread::sleep(Duration::from_millis(1));
    };
    Res { code, out: out.join().unwrap(), err: err.join().unwrap() }
}
fn pids(args: &[&str]) -> Vec<i32> {
    let Output { stdout, .. } = Command::new("pgrep").args(args).output().unwrap();
    String::from_utf8(stdout).unwrap().lines().map(|l| l.parse().unwrap()).collect()
}
fn kill(sig: &str, pid: i32) { Command::new("kill").args([sig, &pid.to_string()]).stderr(Stdio::null()).status().unwrap(); }
fn alive(pid: i32) -> bool { Command::new("kill").args(["-0", &pid.to_string()]).stderr(Stdio::null()).status().unwrap().success() }
fn until(what: &str, mut f: impl FnMut() -> bool) {
    let start = Instant::now();
    while !f() {
        assert!(start.elapsed() < Duration::from_secs(10), "waited too long for {what}");
        std::thread::sleep(Duration::from_millis(5));
    }
}
fn names(dir: &Path) -> Vec<String> {
    let mut v: Vec<_> = fs::read_dir(dir).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
    v.sort();
    v
}

const HELLO: &str = "fn greet() {\n    println!(\"hello\");\n}\n\nfn main() {\n    greet();\n}\n";
const FOREVER: &str = "fn main() {\n    println!(\"started\");\n    loop {}\n}\n";

#[test]
fn run_is_the_same_with_and_without_background_process() {
    let e = Env::new();
    e.write("a.pon", HELLO);
    e.write("panic.pon", "fn main() {\n    println!(\"before\");\n    assert!(false);\n}\n");
    e.write("bad.pon", "fn main() {\n    nope();\n}\n");
    for args in ["run a.pon", "run panic.pon", "run bad.pon", "run bad.pon --json", "check a.pon", "check a.pon --json",
        "test a.pon", "run missing.pon", "run missing.pon --json", "run .", "check bad.pon"] {
        let first = e.pon(args);
        assert_eq!(first, e.pon(args), "second time: {args}");
        assert_eq!(first, e.pon(&format!("{args} --no-daemon")), "direct: {args}");
    }
    assert_eq!(e.pon("run a.pon"), Res { code: Some(0), out: "hello\n".into(), err: "".into() });
    let p = e.pon("run panic.pon");
    assert_eq!((p.code, &*p.out), (Some(101), "before\n"));
    assert!(p.err.contains("panicked at"));
    let b = e.pon("run bad.pon");
    assert_eq!((b.code, &*b.out), (Some(1), ""));
    assert!(b.err.contains("--> bad.pon:2:5\n  |\n2 |     nope();\n  |     ^^^^"), "{}", b.err);
    let j = e.pon("run bad.pon --json");
    assert_eq!((j.code, &*j.err), (Some(1), ""));
    assert!(j.out.starts_with("{\"type\":\"error\",\"code\":\"") && j.out.contains("\"file\":\"bad.pon\",\"start\":16,"), "{}", j.out);
    assert!(j.out.contains("\"line\":2,\"column\":5,"));
    assert_eq!(e.pon("run missing.pon").code, Some(2));
    e.daemon();
}

#[test]
fn only_what_changed_is_compiled_again() {
    let e = Env::new();
    e.write("a.pon", HELLO);
    assert!(e.pon("run a.pon --time").err.contains("(2 of 2 functions)"));
    let r = e.pon("run a.pon --time");
    assert!(r.err.contains("(0 of 2 functions)") && r.err.contains("(background process)"), "{}", r.err);
    e.write("a.pon", &HELLO.replace("hello", "bye"));
    let r = e.pon("run a.pon --time");
    assert!(r.out == "bye\n" && r.err.contains("(1 of 2 functions)"), "{r:?}");
    // The same file under another name shares the work but not the name in messages.
    fs::create_dir(e.path("d")).unwrap();
    assert!(e.pon("run d/../a.pon --time").err.contains("(0 of 2 functions)"));
    // An error, then the fix.
    e.write("a.pon", &HELLO.replace("println!", "nope"));
    assert_eq!(e.pon("run a.pon").code, Some(1));
    e.write("a.pon", HELLO);
    assert_eq!(e.pon("run a.pon").out, "hello\n");
}

/// Constants of constants, of traits, through names, in lengths, patterns and statics.
const CONSTANTS: &str = "\
mod low { pub const BASE: i32 = 3; pub const fn twice(a: i32) -> i32 { a * 2 } }
use low::BASE as FIRST;
const A: i32 = FIRST + 1;
const B: i32 = low::twice(A) + 1;
const C: i32 = B * 10;
const LEN: usize = 2 + B as usize;
struct Pair { a: i32, b: i32 }
const P: Pair = Pair { a: C, b: A };
const LIST: [i32; 3] = [P.a, P.b, 7];
const SUM: i32 = { let mut i = 0; let mut s = 0; while i < 3 { s += LIST[i]; i += 1 } s };
trait Has { const N: i32; const M: i32 = Self::N + SUM; }
struct S;
impl Has for S { const N: i32 = B; }
impl S { const OWN: i32 = <S as Has>::M + 1; }
static TEXTS: [&str; 2] = [\"x\", NAME];
const NAME: &str = \"first\";
fn one() -> i32 { C + SUM }
fn two() -> i32 { SUM + C }
fn three() -> usize { let a = [0u8; LEN]; a.len() }
fn four() -> i32 { S::OWN }
fn five() -> i32 { let r: &'static [i32; 3] = &LIST; r[0] + r[1] }
fn six(x: i32) -> i32 { match x { A => 1, B => 2, _ => 3 } }
fn main() { println!(\"{} {} {} {} {} {} {}\", one(), two(), three(), four(), five(), six(4), TEXTS[1]); }
";

#[test]
fn a_changed_constant_reaches_all_that_use_it() {
    let e = Env::new();
    let run = |src: &str| {
        e.write("a.pon", src);
        let r = e.pon("run a.pon");
        assert_eq!((r.code, r.out, r.err), { let r = e.pon("run a.pon --no-daemon"); (r.code, r.out, r.err) }, "{src}");
        e.pon("run a.pon").out
    };
    let first = run(CONSTANTS);
    assert_eq!(first, "191 191 11 111 94 1 first\n");
    for (old, new, out) in [
        ("BASE: i32 = 3", "BASE: i32 = 4", "232 232 13 134 115 3 first\n"),
        ("a * 2", "a * 3", "271 271 15 155 134 1 first\n"),
        ("a: C, b: A", "a: A, b: C", "191 191 11 111 94 1 first\n"),
        ("i < 3", "i < 2", "184 184 11 104 94 1 first\n"),
        ("for S { const N: i32 = B", "for S { const N: i32 = C", "191 191 11 192 94 1 first\n"),
        ("use low::BASE as FIRST", "const FIRST: i32 = 9", "437 437 23 249 220 3 first\n"),
        ("\"first\"", "\"second\"", "191 191 11 111 94 1 second\n"),
        ("B * 10", "B / 0", ""),
        ("A: i32 = FIRST + 1", "A: i32 = B", ""),
    ] {
        assert_eq!(run(&CONSTANTS.replacen(old, new, 1)), out, "{old} -> {new}");
        assert_eq!(run(CONSTANTS), first, "{new} -> {old}");
    }
}

const ACCOUNTS: &str = "\
const LIMIT: i64 = 500;

#[derive(Clone, Copy, PartialEq, Debug)]
struct Entry {
    from: usize,
    to: usize,
    amount: i64,
}

struct Bank {
    held: [i64; 4],
    log: [Entry; 8],
    count: usize,
    fee: f64,
}

impl Bank {
    fn new() -> Bank {
        Bank { held: [100; 4], log: [Entry { from: 0, to: 0, amount: 0 }; 8], count: 0, fee: 0.0 }
    }

    fn pay(&mut self, e: Entry) -> bool {
        if e.amount > LIMIT || self.held[e.from] < e.amount {
            return false;
        }
        self.held[e.from] -= e.amount;
        self.held[e.to] += e.amount;
        self.log[self.count] = e;
        self.count += 1;
        self.fee += e.amount as f64 * 0.01;
        true
    }

    fn total(&self) -> i64 { sum(&self.held) }
}

fn sum(v: &[i64]) -> i64 {
    let mut t = 0;
    for i in 0..v.len() {
        t += v[i];
    }
    t
}

fn main() {
    let mut bank = Bank::new();
    let ok = bank.pay(Entry { from: 0, to: 1, amount: 70 });
    let not = bank.pay(Entry { from: 0, to: 1, amount: 70 });
    println!(\"{ok} {not} {} {} {:.2} {}\", bank.held[1], bank.total(), bank.fee, bank.fee);
}

#[test]
fn money_is_kept() {
    let mut bank = Bank::new();
    bank.pay(Entry { from: 2, to: 3, amount: 5 });
    assert_eq!(bank.total(), 400);
}

#[test]
fn entries_compare() {
    let e = Entry { from: 1, to: 2, amount: 3 };
    assert!(e == e.clone());
}
";

#[test]
fn structs_methods_arrays_and_constants() {
    let e = Env::new();
    let run = |src: &str, args: &str| {
        e.write("bank.pon", src);
        let r = e.pon(&format!("{args} bank.pon"));
        assert_eq!(r, e.pon(&format!("{args} bank.pon --no-daemon")), "{args} {src}");
        r
    };
    let want = Res { code: Some(0), out: "true false 170 400 0.70 0.7000000000000001\n".into(), err: "".into() };
    assert_eq!(run(ACCOUNTS, "run"), want);
    assert_eq!(run(ACCOUNTS, "run --release"), want);
    // How much is compiled again: a method, a constant, a struct.
    let redone = |from: &str, to: &str, n: &str| {
        e.write("bank.pon", ACCOUNTS);
        e.pon("run bank.pon");
        assert!(ACCOUNTS.contains(from));
        e.write("bank.pon", &ACCOUNTS.replace(from, to));
        let r = e.pon("run bank.pon --time");
        assert!(r.err.contains(&format!("({n} of 7 functions)")), "{to}: {r:?}");
        r.out
    };
    assert_eq!(redone("self.count += 1;", "self.count += 2;", "1"), want.out);
    assert_eq!(redone("LIMIT: i64 = 500", "LIMIT: i64 = 5", "1"), "false false 100 400 0.00 0\n");
    assert_eq!(redone("    amount: i64,\n}", "    amount: i64,\n    note: u8,\n}", "6"), "");
    assert_eq!(redone("fee: f64,", "fee: f64, // paid", "0"), want.out);
    // A panic in a method shows its line and column in the file.
    let r = run(&ACCOUNTS.replace("sum(&self.held) }", "self.held[self.count + 9] }"), "run");
    assert_eq!((r.code, &*r.out), (Some(101), ""));
    assert!(r.err.contains("panicked at bank.pon:34:30") && r.err.contains("index out of bounds: the len is 4 but the index is 10"), "{}", r.err);
    // An error in a declaration, seen again by the next command.
    for _ in 0..2 {
        let r = run(&ACCOUNTS.replace("held: [i64; 4]", "held: [i46; 4]"), "run");
        assert!(r.code == Some(1) && r.err.contains("--> bank.pon:11:11") && r.err.contains("1 error in bank.pon"), "{}", r.err);
    }
    // Tests reached through methods.
    assert_eq!(e.pon("test bank.pon").code, Some(1));
    e.write("bank.pon", ACCOUNTS);
    assert!(e.pon("test bank.pon").out.starts_with("ok: 2 passed"));
    e.write("bank.pon", &ACCOUNTS.replace("sum(&self.held) }", "sum(&self.held) + 0 }"));
    assert!(e.pon("test bank.pon").out.starts_with("ok: 1 passed, 0 failed, 1 skipped"));
    e.write("bank.pon", &ACCOUNTS.replace("LIMIT: i64 = 500", "LIMIT: i64 = 400"));
    assert!(e.pon("test bank.pon").out.starts_with("ok: 1 passed, 0 failed, 1 skipped"));
}

const NOTES: &str = r##"#[derive(Clone, Debug, PartialEq)]
struct Note {
    title: String,
    tags: Vec<String>,
}

struct Book {
    notes: Vec<Note>,
}

impl Book {
    fn add(&mut self, line: &str) {
        let mut title = String::new();
        let mut tags = Vec::new();
        for word in line.split(' ') {
            if word.starts_with('#') {
                tags.push(word[1..].to_string());
            } else {
                title.push_str(word);
                title.push(' ');
            }
        }
        self.notes.push(Note { title: title.trim().to_string(), tags });
    }

    fn with(&self, tag: &str) -> Vec<String> {
        let mut found = Vec::new();
        for n in &self.notes {
            if n.tags.contains(&tag.to_string()) {
                found.push(n.title.clone());
            }
        }
        found
    }
}

fn book() -> Book {
    let mut b = Book { notes: Vec::new() };
    for line in "buy milk #home\ncall Zoë #work #home\n\"plan\" #work".lines() {
        b.add(line);
    }
    b
}

fn main() {
    let b = book();
    eprintln!("{} notes", b.notes.len());
    println!("{}", b.with("home").join(", "));
    println!("{:?}", b.notes[2]);
    print!("{:>8}|", b.notes[1].title);
    if b.with("work").len() == 2 {
        eprint!("two at work");
        std::process::exit(3);
    }
}

#[test]
fn finds() {
    assert_eq!(book().with("work"), ["call Zoë", "\"plan\""]);
}

#[test]
fn nothing_to_find() {
    assert!(book().with("play").is_empty(), "{:?}", book().with("play"));
}
"##;

#[test]
fn texts_and_vectors() {
    let e = Env::new();
    let run = |src: &str, args: &str| {
        e.write("notes.pon", src);
        let r = e.pon(&format!("{args} notes.pon"));
        assert_eq!(r, e.pon(&format!("{args} notes.pon --no-daemon")), "{args} {src}");
        r
    };
    let out = "buy milk, call Zoë\nNote { title: \"\\\"plan\\\"\", tags: [\"work\"] }\ncall Zoë|";
    let want = Res { code: Some(3), out: out.into(), err: "3 notes\ntwo at work".into() };
    assert_eq!(run(NOTES, "run"), want);
    assert_eq!(run(NOTES, "run --release"), want);
    for args in ["build notes.pon -o notes", "build --release notes.pon -o notes"] {
        assert_eq!(e.pon(args).code, Some(0));
        assert_eq!(finish(Command::new(e.path("notes")).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap()), want);
    }
    let t = run(NOTES, "test --timeout 9");
    assert!(t.out.starts_with("ok: 2 passed"), "{t:?}");
    // A message made when it is needed, and the position of the panic.
    let r = run(&NOTES.replace("std::process::exit(3)", "panic!(\"{:?} and {}\", b.notes[0].tags, b.notes[0].title)"), "run");
    assert_eq!((r.code, &*r.out), (Some(101), out));
    assert!(r.err.contains("panicked at notes.pon:53:9:\n[\"home\"] and buy milk\n"), "{}", r.err);
    // An edit of one function keeps the others, also what copies and frees the structs.
    e.write("notes.pon", NOTES);
    let of = |r: &Res| r.err.split_once(" functions)").unwrap().0.rsplit_once('(').unwrap().1.to_string();
    e.pon("run notes.pon");
    let all = of(&e.pon("run notes.pon --time"));
    let all = all.strip_prefix("0 of ").unwrap();
    e.write("notes.pon", &NOTES.replace("title.push(' ')", "title.push('_')"));
    let r = e.pon("run notes.pon --time");
    assert_eq!((of(&r), r.out.contains("buy_milk_, call_Zoë_")), (format!("1 of {all}"), true), "{r:?}");
}

const NAMES: &str = r##"struct Book { names: Vec<String>, best: usize }
impl Book {
    fn best(&self) -> &str { &self.names[self.best] }
    fn best_mut(&mut self) -> &mut String { &mut self.names[self.best] }
}
fn longest<'a>(a: &'a str, b: &'a str) -> &'a str {
    if a.len() >= b.len() { a } else { b }
}
fn kept<'a>(a: &'a str, b: &str) -> &'a str {
    let mut last = a;
    for w in a.split(' ') {
        if w != b { last = w; }
    }
    last
}
fn show(text: &str) {
    let r;
    {
        let other = text.to_string() + " x";
        r = kept(text, &other);
    }
    println!("{r}");
}
fn main() {
    let mut book = Book { names: vec!["Ann Lee".to_string(), "Bo".to_string()], best: 1 };
    let name = book.best_mut();
    name.push_str(" Li");
    *name += "!";
    let first = &book.names[0];
    println!("{} {}", longest(first, book.best()), first.len());
    show("one two");
}
"##;

#[test]
fn references_are_kept() {
    let e = Env::new();
    let run = |src: &str, args: &str| {
        e.write("n.pon", src);
        let r = e.pon(&format!("{args} n.pon"));
        assert_eq!(r, e.pon(&format!("{args} n.pon --no-daemon")), "{args} {src}");
        r
    };
    let want = Res { code: Some(0), out: "Ann Lee 7\ntwo\n".into(), err: "".into() };
    assert_eq!(run(NAMES, "run"), want);
    assert_eq!(run(NAMES, "run --release"), want);
    // A lifetime is part of what the callers see: when it changes, they are looked at again.
    let bad = NAMES.replace("b: &str) -> &'a str {\n    let mut", "b: &'a str) -> &'a str {\n    let mut");
    assert_ne!(NAMES, bad);
    let r = run(&bad, "check");
    assert!(r.code == Some(1) && r.err.contains("error[borrowed-too-short]") && r.err.contains("used again through `r` on line 22"), "{r:?}");
    // The lines that a message names move with the text.
    let r = run(&format!("\n\n{bad}"), "check");
    assert!(r.err.contains("used again through `r` on line 24"), "{r:?}");
    assert_eq!(run(NAMES, "run"), want);
    // And only they are compiled again.
    let redone = |src: &str| { e.write("n.pon", src); e.pon("run n.pon --time").err.split_once(" functions)").unwrap().0.rsplit_once('(').unwrap().1.to_string() };
    let fine = NAMES.replace("r = kept(text, &other);", "r = kept(text, &other); println!(\"{r}\");");
    let all = redone(&fine).split_once(" of ").unwrap().1.to_string();
    let named = fine.replace("fn longest<'a>(a: &'a str, b: &'a str) -> &'a str {\n    if a.len() >= b.len() { a } else { b }", "fn longest<'a>(a: &'a str, b: &'a str) -> &'a str {\n    a");
    assert_eq!(redone(&named), format!("1 of {all}"));
    assert_eq!(redone(&named.replace("(a: &'a str, b: &'a str) -> &'a str {\n    a", "(a: &'a str, b: &str) -> &'a str {\n    a")), format!("2 of {all}"));
}

const COMMANDS: &str = r##"#[derive(Debug, Clone, PartialEq)]
enum Command {
    Add { name: String, amount: i64 },
    Take(String, i64),
    Show,
}
#[derive(Debug)]
enum Problem {
    Empty,
    Unknown(String),
    Amount(ParseIntError),
}
fn amount(text: &str) -> Result<i64, Problem> {
    match text.parse::<i64>() {
        Ok(n) => Ok(n),
        Err(e) => Err(Problem::Amount(e)),
    }
}
fn read(line: &str) -> Result<Command, Problem> {
    let Some((first, rest)) = line.split_once(' ') else {
        return if line == "show" { Ok(Command::Show) } else if line.is_empty() { Err(Problem::Empty) } else { Err(Problem::Unknown(line.to_string())) };
    };
    let (name, n) = rest.split_once('=').unwrap_or((rest, "1"));
    match first {
        "add" => Ok(Command::Add { name: name.to_string(), amount: amount(n)? }),
        "take" => Ok(Command::Take(name.to_string(), amount(n)?)),
        other => Err(Problem::Unknown(other.to_string())),
    }
}
fn change(c: &Command) -> i64 {
    match c {
        Command::Add { amount, .. } => *amount,
        Command::Take(_, n) => -n,
        Command::Show => 0,
    }
}
fn twice(n: i64) -> i64 { n * 2 }
fn main() -> Result<(), Problem> {
    let mut sum = 0;
    for line in ["add tea=5", "take tea=2", "show", "add milk"] {
        let c = read(line)?;
        sum += change(&c);
        println!("{c:?} {sum}");
    }
    println!("{}", twice(sum));
    read("add tea=x")?;
    Ok(())
}
#[test]
fn reads() {
    assert_eq!(change(&read("take a=7").unwrap()), -7);
}
"##;

#[test]
fn choices() {
    let e = Env::new();
    let commands = COMMANDS.replace("ParseIntError", "std::num::ParseIntError");
    let run = |src: &str, args: &str| {
        e.write("c.pon", src);
        let r = e.pon(&format!("{args} c.pon"));
        assert_eq!(r, e.pon(&format!("{args} c.pon --no-daemon")), "{args} {src}");
        r
    };
    let want = Res {
        code: Some(1),
        out: "Add { name: \"tea\", amount: 5 } 5\nTake(\"tea\", 2) 3\nShow 3\nAdd { name: \"milk\", amount: 1 } 4\n8\n".into(),
        err: "Error: Amount(ParseIntError { kind: InvalidDigit })\n".into(),
    };
    assert_eq!(run(&commands, "run"), want);
    assert_eq!(run(&commands, "run --release"), want);
    assert!(run(&commands, "test").out.starts_with("ok: 1 passed"));
    // The functions that see an enum are compiled again when it changes, and no others.
    e.write("c.pon", &commands);
    let of = |r: &Res| r.err.split_once(" functions)").unwrap().0.rsplit_once('(').unwrap().1.split_once(" of ").map(|(a, b)| (a.parse::<usize>().unwrap(), b.parse::<usize>().unwrap())).unwrap();
    e.pon("run c.pon");
    assert_eq!(of(&e.pon("run c.pon --time")).0, 0);
    let more = commands.replace("    Show,\n}", "    Show,\n    Clear(u8),\n}");
    let r = run(&more, "run");
    assert!(r.code == Some(1) && r.err.contains("error[non-exhaustive]") && r.err.contains("Clear(_)"), "{}", r.err);
    // Another order gives the variants other numbers, which nobody can observe.
    let turned = commands.replace("    Take(String, i64),\n    Show,\n", "    Show,\n    Take(String, i64),\n");
    e.write("c.pon", &turned);
    let r = e.pon("run c.pon --time");
    assert_eq!((r.code, &r.out), (want.code, &want.out));
    let (some, all) = of(&r);
    assert!((3..all).contains(&some), "{some} of {all}");
    assert_eq!(e.pon("run c.pon --no-daemon"), want);
    // With arms for it, all is well again.
    let full = more.replace("Command::Show => 0,", "Command::Show | Command::Clear(_) => 0,");
    assert_eq!(run(&full, "run"), want);
    e.write("c.pon", &full.replace("n * 2", "n + n"));
    let r = e.pon("run c.pon --time");
    assert_eq!((of(&r).0, &r.out), (1, &want.out));
}

/// Random functions that keep references do the same as with rustc, optimized or not.
#[test]
fn random_kept_references() {
    if Command::new("rustc").arg("--version").output().is_err() { return }
    let e = Env::new();
    let mut r = kept::Rng(77);
    let cases: Vec<String> = (0..400).map(|n| kept::function(&mut r, n)).collect();
    let mut left: Vec<usize> = (0..cases.len()).collect();
    let first = kept::PRELUDE.matches('\n').count();
    let source = |left: &[usize]| {
        let calls: String = left.iter().map(|n| format!("println!(\"#{n}\"); r{n}(); ")).collect();
        format!("{}{}fn main() {{ {calls}}}\n", kept::PRELUDE, left.iter().map(|&n| &cases[n][..]).collect::<String>())
    };
    // Leave out what is refused, and then what panics.
    e.write("k.pon", &source(&left));
    let errors = e.pon("check k.pon --json");
    let lines: Vec<usize> = errors.out.lines().filter_map(|l| l.split_once("\"line\":")?.1.split(',').next()?.parse().ok()).collect();
    left = left.iter().enumerate().filter(|(i, _)| !lines.contains(&(first + 2 * i + 1)) && !lines.contains(&(first + 2 * i + 2))).map(|l| *l.1).collect();
    let ours = loop {
        e.write("k.pon", &source(&left));
        let r = e.pon("run k.pon");
        if r.code == Some(0) { break r }
        assert_eq!(r.code, Some(101), "{}", r.err);
        let last = r.out.rsplit_once('#').unwrap().1.lines().next().unwrap().parse::<usize>().unwrap();
        left.retain(|n| *n != last);
    };
    assert!(left.len() > 100, "{}", left.len());
    assert_eq!(e.pon("run k.pon --release"), ours);
    e.write("k.rs", &source(&left));
    let made = Command::new("rustc").args(["--edition", "2024", "-Awarnings", "-o"]).arg(e.path("k")).arg(e.path("k.rs")).output().unwrap();
    assert!(made.status.success(), "{}", String::from_utf8_lossy(&made.stderr));
    let theirs = Command::new(e.path("k")).output().unwrap();
    assert!(String::from_utf8(theirs.stdout).unwrap() == ours.out, "{}", source(&left));
}

#[test]
fn examples() {
    let e = Env::new();
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples");
    for name in ["hello.pon", "shop.pon", "words.pon"] {
        e.write(name, &fs::read_to_string(dir.join(name)).unwrap());
        let r = e.pon(&format!("run {name}"));
        assert_eq!((r.code, &*r.err), (Some(0), ""), "{name}");
        assert_eq!(e.pon(&format!("run --release {name}")), r, "{name}");
        let t = e.pon(&format!("test {name}"));
        assert!(t.code == Some(0), "{name}: {t:?}");
        if name == "words.pon" { assert!(r.out.contains("the       |    5 | [1, 2, 3] #####\n"), "{}", r.out) }
    }
}

#[test]
fn each_print_is_one_write() {
    let e = Env::new();
    e.write("a.pon", "fn main() {\n    let v = vec![1, 2];\n    eprintln!(\"{:?} {}\", v, \"é\".repeat(3));\n    eprint!(\"a{}b\", v[1]);\n    eprintln!();\n}\n");
    for args in ["build a.pon", "build a.pon --release"] {
        assert_eq!(e.pon(args).code, Some(0));
        // Each write to such a socket is a message of its own.
        let (ours, theirs) = std::os::unix::net::UnixDatagram::pair().unwrap();
        let status = Command::new(e.path("a")).stderr(Stdio::from(std::os::fd::OwnedFd::from(theirs))).status().unwrap();
        assert!(status.success());
        ours.set_nonblocking(true).unwrap();
        let mut got = vec![];
        let mut buf = [0; 100];
        while let Ok(n) = ours.recv(&mut buf) { got.push(String::from_utf8_lossy(&buf[..n]).into_owned()) }
        assert_eq!(got, ["[1, 2] ééé\n", "a2b", "\n"], "{args}");
    }
}

/// A long series of edits, some of them broken: after each, the background
/// process must give the very bytes and errors that a build from nothing does.
#[test]
fn many_edits_match_builds_from_nothing() {
    let e = Env::new();
    let mut seed = 7u64;
    let mut rnd = |n: u64| { seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407); (seed >> 33) % n };
    // Each function: (comment above, text printed, function called, broken)
    let mut fns: Vec<(bool, u64, u64, bool)> = (0..12).map(|i| (false, i, 0, false)).collect();
    let mut order: Vec<usize> = (0..12).collect();
    let (mut good, mut bad) = (0, 0);
    for _ in 0..60 {
        let i = rnd(12) as usize;
        match rnd(6) {
            0 => fns[i].0 ^= true,
            1 => fns[i].1 = rnd(100),
            // Calls go to lower numbers only, so that programs end.
            2 | 3 => fns[i].2 = rnd(i as u64 + 1),
            4 => order.swap(i, rnd(12) as usize),
            _ => fns[i].3 = !fns[i].3,
        }
        for f in &mut fns { if rnd(4) == 0 { f.3 = false; } }
        let mut src = String::new();
        for &i in &order {
            let (comment, text, callee, broken) = fns[i];
            if comment { src += "// a comment\n\n"; }
            src += &format!("fn f{i}() {{\n    println!(\"{text}\");\n");
            if i > 0 { src += &format!("    f{callee}();\n"); }
            if broken { src += "    nope();\n"; }
            src += "}\n";
        }
        src += "fn main() {\n    f11();\n    f10();\n}\n";
        e.write("a.pon", &src);
        let (a, b) = (e.pon("build a.pon -o x --json"), e.pon("build a.pon -o y --json --no-daemon"));
        assert_eq!(a, b, "{src}");
        if a.code == Some(0) {
            let read = |n: &str| { let b = fs::read(e.path(n)).unwrap(); fs::remove_file(e.path(n)).unwrap(); b };
            assert!(read("x") == read("y"), "different programs for {src}");
            assert_eq!(e.pon("run a.pon"), e.pon("run a.pon --no-daemon"));
            good += 1;
        } else { bad += 1; }
    }
    assert!(good > 10 && bad > 10, "{good} good and {bad} bad edits");
}

/// The same for what the values of constants are made of: `const fn`, other constants, those of traits, statics.
#[test]
fn edits_of_constants_reach_all_that_use_them() {
    let e = Env::new();
    let mut seed = 3u64;
    let mut rnd = |n: u64| { seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407); (seed >> 33) % n };
    let mut n = [2u64, 1, 3, 5, 1, 2];
    let (mut good, mut bad) = (0, 0);
    for _ in 0..50 {
        n[rnd(6) as usize] = rnd(7);
        let [a, b, c, d, f, g] = n;
        let src = format!("const fn grow(x: usize) -> usize {{\n    if x == 0 {{ {a} }} else {{ grow(x - 1) + {b} }}\n}}\n\
            const LEN: usize = grow({c});\n\
            trait Size {{\n    const SIZE: usize;\n    const TWICE: usize = grow(Self::SIZE) * 2;\n}}\n\
            struct A;\nimpl Size for A {{\n    const SIZE: usize = {d};\n}}\n\
            struct B;\nimpl Size for B {{\n    const SIZE: usize = LEN;\n    const TWICE: usize = 10 / {f};\n}}\n\
            static TABLE: [usize; LEN] = [grow({g}); LEN];\n\
            struct M<const N: usize>;\nimpl<const N: usize> M<N> {{\n    const OK: () = assert!(N > {g}, \"too small\");\n    fn show(&self) {{\n        Self::OK;\n        println!(\"{{N}}\");\n    }}\n}}\n\
            fn twice<T: Size>() -> usize {{\n    T::TWICE + 1\n}}\n\
            fn main() {{\n    println!(\"{{}} {{}} {{:?}} {{}}\", twice::<A>(), twice::<B>(), TABLE, A::SIZE);\n    M::<4>.show();\n}}\n");
        e.write("a.pon", &src);
        let (x, y) = (e.pon("build a.pon -o x --json"), e.pon("build a.pon -o y --json --no-daemon"));
        assert_eq!(x, y, "{src}");
        if x.code == Some(0) {
            assert!(fs::read(e.path("x")).unwrap() == fs::read(e.path("y")).unwrap(), "different programs for {src}");
            good += 1;
        } else { bad += 1; }
    }
    assert!(good > 10 && bad > 10, "{good} good and {bad} bad edits");
}

#[test]
fn main_is_needed_only_to_run() {
    let e = Env::new();
    e.write("lib.pon", "fn f() {\n}\n");
    for d in ["", " --no-daemon"] {
        assert_eq!(e.pon(&format!("check lib.pon{d}")).code, Some(0));
        assert_eq!(e.pon(&format!("test lib.pon{d}")).code, Some(0));
        for c in ["run", "build"] {
            let r = e.pon(&format!("{c} lib.pon --json{d}"));
            assert!(r.code == Some(1) && r.out.contains("\"code\":\"missing-main\""), "{r:?}");
        }
    }
    assert_eq!(names(&e.root.join("work")), ["lib.pon"]);
}

#[test]
fn build_writes_only_the_output() {
    let e = Env::new();
    e.write("a.pon", HELLO);
    for d in ["", " --no-daemon"] {
        let r = e.pon(&format!("build a.pon -o out{d}"));
        assert_eq!((r.code, &*r.err), (Some(0), "built out\n"));
        assert_eq!(names(&e.root.join("work")), ["a.pon", "out"]);
        let first = fs::metadata(e.path("out")).unwrap().ino();
        let ran = Command::new(e.path("out")).output().unwrap();
        assert_eq!(ran.stdout, b"hello\n");
        e.pon(&format!("build a.pon -o out{d}"));
        assert_ne!(first, fs::metadata(e.path("out")).unwrap().ino(), "must be a new file, not an overwritten one");
        fs::remove_file(e.path("out")).unwrap();
    }
    assert_eq!(e.pon("build a.pon").err, "built a\n");
    fs::remove_file(e.path("a")).unwrap();

    // Never over the source, a directory, or after an error.
    e.write("prog", HELLO);
    assert_eq!(e.pon("build prog").code, Some(2));
    assert_eq!(e.pon("build a.pon -o a.pon").code, Some(2));
    assert_eq!(e.pon("build a.pon -o .").code, Some(2));
    assert_eq!(e.pon("build a.pon -o no/such/dir").code, Some(2));
    e.write("bad.pon", "fn main() {\n    nope();\n}\n");
    assert_eq!(e.pon("build bad.pon").code, Some(1));
    assert_eq!(names(&e.root.join("work")), ["a.pon", "bad.pon", "prog"]);
    assert_eq!(fs::read_to_string(e.path("prog")).unwrap(), HELLO);
}

const TESTS: &str = "fn helper() {\n}\n\n#[test]\nfn good() {\n    helper();\n}\n\n#[test]\nfn bad() {\n    println!(\"from bad\");\n    assert!(false);\n}\n\n#[test]\nfn hangs() {\n    loop {}\n}\n\n#[test]\nfn also_good() {\n}\n";

#[test]
fn tests_report_failures_and_skip_unchanged_passes() {
    let e = Env::new();
    e.write("t.pon", TESTS);
    for d in ["", " --no-daemon"] {
        let r = e.pon(&format!("test t.pon --timeout 1.5{d}"));
        assert_eq!(r.code, Some(1));
        assert!(r.out.contains("FAILED bad at t.pon:10: panicked\n  stderr:\n    panicked at "), "{}", r.out);
        assert!(r.out.contains("\n  stdout:\n    from bad\n"), "{}", r.out);
        assert!(r.out.contains("FAILED hangs at t.pon:16: still running after 1.5 s"), "{}", r.out);
        assert!(r.out.ends_with("\nFAILED: 2 passed, 2 failed\n"), "{}", r.out);
    }
    let r = e.pon("test t.pon --timeout 1.5 --json");
    assert_eq!(r.out.lines().count(), 3, "{}", r.out);
    assert!(r.out.contains("{\"type\":\"test\",\"name\":\"bad\",\"status\":\"failed\",\"reason\":\"panicked\",\"file\":\"t.pon\",\"line\":10,"));
    assert!(r.out.contains("\"stdout\":\"from bad\\n\",") && r.out.contains("\"status\":\"timed-out\""));
    assert!(r.out.ends_with("{\"type\":\"summary\",\"passed\":0,\"failed\":2,\"skipped\":2,\"ignored\":0}\n"));

    let fixed = TESTS.replace("assert!(false)", "assert!(true)").replace("loop {}", "assert!(true)");
    e.write("t.pon", &fixed);
    let r = e.pon("test t.pon");
    assert_eq!((r.code, &*r.out), (Some(0), "ok: 2 passed, 0 failed, 2 skipped (passed before, nothing they use changed)\n"));
    assert!(e.pon("test t.pon").out.starts_with("ok: 0 passed, 0 failed, 4 skipped"));
    // Changing the helper reaches only the test that calls it.
    e.write("t.pon", &fixed.replace("helper() {\n}", "helper() {\n    println!(\"x\");\n}"));
    assert!(e.pon("test t.pon").out.starts_with("ok: 1 passed, 0 failed, 3 skipped"));
}

/// What `rustc --test` says about these, and with `-O` the opposite of the first four.
const TWO_WAYS: &str = r##"fn add(a: u8, b: u8) -> u8 { a + b }
fn small(v: &[i32], i: usize) -> i32 { v[i] }
#[cfg(debug_assertions)] fn way() -> &'static str { "debug" }
#[cfg(not(debug_assertions))] fn way() -> &'static str { "release" }
#[test] fn wraps() { let b = std::hint::black_box(200); assert_eq!(add(b, 100), 44); }
#[test] #[should_panic(expected = "attempt to add with overflow")] fn overflows() { let b = std::hint::black_box(200); add(b, 100); }
#[test] #[should_panic] fn checks() { debug_assert!(way().len() == 1); }
#[test] fn is_release() { assert_eq!((way(), cfg!(debug_assertions)), ("release", false)); }
#[test] #[should_panic(expected = "the len is 2 but the index is 5")] fn index() { small(&[1, 2], std::hint::black_box(5)); }
#[test] #[ignore] fn later() { panic!("x") }
fn main() { println!("{} {}", way(), small(&[7], 0)); }
"##;

#[test]
fn tests_with_release() {
    let e = Env::new();
    e.write("t.pon", TWO_WAYS);
    // All three that pass are run, or known.
    let three = |r: &Res| { let n = |w: &str| r.out.rsplit_once(w).map_or(0, |(a, _)| a.rsplit([' ', '\n']).next().unwrap().parse::<u32>().unwrap()); n(" passed, 2 failed") + n(" skipped (") };
    let failed = |r: &Res| r.out.lines().filter_map(|l| Some(l.strip_prefix("FAILED ")?.split_once(" at ")?.0.to_string())).collect::<Vec<_>>();
    for more in ["", " --no-daemon"] {
        // One after the other, so that what one way knows is there for the next.
        for _ in 0..2 {
            let r = e.pon(&format!("test t.pon{more}"));
            assert_eq!((r.code, failed(&r)), (Some(1), vec!["wraps".into(), "is_release".into()]), "{}", r.out);
            assert_eq!(three(&r), 3, "{}", r.out);
            let r = e.pon(&format!("test --release t.pon{more}"));
            assert_eq!((r.code, failed(&r)), (Some(1), vec!["overflows".into(), "checks".into()]), "{}", r.out);
            assert!(three(&r) == 3 && r.out.contains(", 2 failed, 1 ignored"), "{}", r.out);
            let r = e.pon(&format!("run --release t.pon{more}"));
            assert_eq!((r.code, &*r.out), (Some(0), "release 7\n"), "{}", r.err);
        }
        let r = e.pon(&format!("test --release --json t.pon{more}"));
        assert!(r.out.contains("\"name\":\"overflows\",\"status\":\"failed\",\"reason\":\"it did not panic, as `#[should_panic]` wants\""), "{}", r.out);
    }
    // What passed runs again only if something changed that it uses, or the way to build.
    let good = "fn two() -> i32 { 2 }\nfn three() -> i32 { 3 }\n#[test] fn a() { assert_eq!(two(), 2); }\n#[test] fn b() { assert_eq!(three(), 3); }\n";
    let says = |args: &str, want: &str| { let r = e.pon(args); assert!(r.code == Some(0) && r.out.starts_with(want), "{args}: {r:?}") };
    e.write("t.pon", good);
    says("test t.pon --release", "ok: 2 passed, 0 failed\n");
    says("test t.pon --release", "ok: 0 passed, 0 failed, 2 skipped");
    e.write("t.pon", &good.replace("{ 2 }", "{ 1 + 1 }"));
    says("test t.pon --release", "ok: 1 passed, 0 failed, 1 skipped");
    says("test t.pon", "ok: 2 passed, 0 failed\n");
    says("test t.pon --release", "ok: 2 passed, 0 failed\n");
    // A file that is checked once more for tests.
    e.write("t.pon", &format!("{good}trait T {{ fn f(&self) -> u8; }}\n#[cfg(test)] impl T for u8 {{ fn f(&self) -> u8 {{ self + 1 }} }}\n#[test] fn c() {{ assert_eq!(std::hint::black_box(255u8).f(), 0); }}\n"));
    says("test t.pon --release", "ok: 3 passed, 0 failed\n");
    assert_eq!(e.pon("test t.pon").code, Some(1));
    says("test t.pon --release --no-daemon", "ok: 3 passed, 0 failed\n");
    // One that looks outside runs again, also if the function that does is part of another by then.
    e.write("t.pon", "fn look() -> bool { std::path::Path::new(\"there\").exists() }\n#[test] fn a() { assert!(!look()); }\n#[test] fn b() {}\n");
    says("test t.pon --release", "ok: 2 passed, 0 failed\n");
    says("test t.pon --release", "ok: 1 passed, 0 failed, 1 skipped");
    e.write("there", "");
    assert_eq!(e.pon("test t.pon --release").code, Some(1));
}

/// Ordinary code sees the traits and `impl` blocks with `#[cfg(test)]` for `test`, as in `rustc --test`, and only there.
#[test]
fn tests_see_what_is_only_for_tests() {
    let e = Env::new();
    let base = "trait A { fn f(&self) -> i32; }\nimpl A for i32 { fn f(&self) -> i32 { 1 } }\nfn two() -> i32 { 2 }\nfn one() -> i32 { 5i32.f() }\n#[test] fn a() { assert_eq!(one(), 1); }\n#[test] fn b() { assert_eq!(two(), 2); }\nfn main() { println!(\"{}\", one()); }\n";
    let mock = "#[cfg(test)] trait B { fn g(&self) -> i32; }\n#[cfg(test)] impl B for i32 { fn g(&self) -> i32 { 3 } }\n#[test] fn c() { assert_eq!(4.g(), 3); }\n";
    let test = |src: &str| { e.write("t.rs", src); let r = e.pon("test t.rs"); (r.code, r.out + &r.err) };
    let says = |src: &str, want: &str| { let r = test(src); assert!(r.0 == Some(0) && r.1.starts_with(want), "{r:?}") };
    let runs = |out: &str| { let r = e.pon("run t.rs"); assert_eq!((r.code, &*r.out), (Some(0), out), "{}", r.err) };
    says(base, "ok: 2 passed, 0 failed\n");
    let with = format!("{base}{mock}");
    says(&with, "ok: 3 passed, 0 failed\n");
    runs("1\n");
    says(&with, "ok: 0 passed, 0 failed, 3 skipped");
    // Only the test that calls what changed runs again.
    let other = with.replace("{ 2 }\n", "{ 1 + 1 }\n");
    assert_ne!(other, with);
    says(&other, "ok: 1 passed, 0 failed, 2 skipped");
    // Now the method has two meanings, but not for `run`.
    let two = other.replace("fn g(", "fn f(").replace("4.g()", "B::f(&4)");
    let r = test(&two);
    assert!(r.0 != Some(0) && r.1.contains("error[ambiguous-method]") && r.1.contains("this is so only for `test`"), "{r:?}");
    runs("1\n");
    let r = e.pon("test t.rs --no-daemon");
    assert!(r.code != Some(0) && r.err.contains("error[ambiguous-method]"), "{}", r.err);
    // What failed before is not taken for passed, with or without the other engine.
    let bad = other.replace("for i32 { fn f(&self) -> i32 { 1 } }", "for i32 { fn f(&self) -> i32 { 9 } }");
    assert_ne!(bad, other);
    let r = test(&bad);
    assert!(r.0 == Some(1) && r.1.contains("FAILED: 1 passed, 1 failed, 1 skipped"), "{r:?}"); // `c` was another one in between
    let r = test(&bad.replace(mock, ""));
    assert!(r.0 == Some(1) && r.1.contains("FAILED a at t.rs:5"), "{r:?}");
    runs("9\n");
    says(base, "ok: ");
    says(&with, "ok: 3 passed, 0 failed\n");
}

#[test]
fn many_tests_run_once_each() {
    let e = Env::new();
    let src: String = (0..100).map(|i| format!("#[test]\nfn t{i}() {{\n    assert!({});\n}}\n", i % 10 != 0)).collect();
    e.write("t.pon", &src);
    for d in ["", " --no-daemon"] {
        let r = e.pon(&format!("test t.pon{d}"));
        assert!(r.out.ends_with("FAILED: 90 passed, 10 failed\n"), "{}", r.out);
        assert_eq!(r.out.matches("FAILED t").count(), 10);
        if d.is_empty() { e.pon("stop"); }
    }
}

/// What rustc's own test program says about each of these is in the name of the test.
const PANICS: &str = r##"
fn fail(r: Result<i32, String>) -> i32 { r.unwrap() }
#[test] #[should_panic] fn ok_any() { panic!("x"); }
#[test] #[should_panic] fn failed_none() { }
#[should_panic] #[test] fn ok_index() { let v: Vec<i32> = vec![]; v[0]; }
#[test] #[should_panic(expected = "does not fit")] fn ok_part() { panic!("this does not fit here"); }
#[test] #[should_panic(expected = "does not fit",)] fn failed_other() { panic!("other"); }
#[test] #[should_panic = "abc"] fn ok_short() { panic!("xabcx"); }
#[test] #[should_panic(expected = "q\"\\ \u{e9}")] fn ok_escapes() { panic!("q\"\\ é"); }
#[test] #[should_panic(expected = r"q\d")] fn ok_raw() { panic!("q\\d"); }
#[test] #[should_panic(expected = "panicked")] fn failed_word() { panic!("x"); }
#[test] #[should_panic(expected = "a.pon")] fn failed_place() { panic!("x"); }
#[test] #[should_panic(expected = "printed")] fn failed_printed() { eprintln!("printed"); panic!("x"); }
#[test] #[should_panic(expected = "a\nb")] fn ok_lines() { panic!("a\nb\nc"); }
#[test] #[should_panic(expected = "x\n")] fn failed_line() { panic!("x"); }
#[test] #[should_panic] fn failed_exit() { std::process::exit(101); }
#[test] #[should_panic(expected = "a")] fn failed_fake() { eprintln!("panicked at x:1:1:\na"); }
#[test] #[should_panic(expected = "boom")] fn failed_fake_exit() { eprintln!("panicked at x:1:1:\nboom"); std::process::exit(101); }
#[test] #[should_panic(expected = "hello")] fn ok_quoting() { panic!("hello\npanicked at x.rs:1:1:\nworld"); }
#[test] #[should_panic(expected = "first")] fn ok_long() { panic!("first {}", "-".repeat(50_000)); }
#[test] #[should_panic(expected = "`Result::unwrap()` on an `Err` value: \"why\"")] fn ok_unwrap() { fail(Err("why".into())); }
#[test] #[should_panic(expected = "left == right")] fn ok_equal() { assert_eq!(1, 2); }
#[test] #[ignore] fn ignored_plain() { panic!("x"); }
#[test] #[ignore = "slow"] #[should_panic] fn ignored_why() { }
#[test] fn ok_usual() { }
macro_rules! t { ($n:ident, $e:literal) => { #[test] #[should_panic(expected = $e)] fn $n() { panic!("abc") } } }
t!(ok_macro, "b");
t!(failed_macro, "x");
"##;

#[test]
fn tests_that_should_panic() {
    let e = Env::new();
    e.write("a.pon", PANICS);
    let r = e.pon("test --json a.pon");
    let mut seen = [0; 3];
    for l in r.out.lines().filter(|l| l.starts_with("{\"type\":\"test\"")) {
        let i = ["ok", "failed", "ignored"].iter().position(|k| l.contains(&format!("\"name\":\"{k}_"))).unwrap();
        assert!(l.contains(&format!("\"status\":\"{}\"", ["passed", "failed", "ignored"][i])), "{l}");
        seen[i] += 1;
    }
    assert_eq!(seen, [13, 10, 2]);
    assert!(r.out.ends_with("{\"type\":\"summary\",\"passed\":13,\"failed\":10,\"skipped\":0,\"ignored\":2}\n"), "{}", r.out);
    // What passed before is asked again when only what is expected of it is another.
    e.write("a.pon", &PANICS.replace("#[test] #[should_panic] fn ok_any", "#[test] fn ok_any").replace("\"left == right\"", "\"left != right\"").replace("#[ignore] ", ""));
    let r = e.pon("test a.pon");
    assert!(r.out.contains("FAILED ok_any at a.pon:3: panicked\n") && r.out.contains("FAILED ok_equal at a.pon:22: panicked, but without \"left != right\" in the message\n"), "{}", r.out);
    assert!(r.out.contains("FAILED ignored_plain ") && r.out.contains("FAILED failed_none at a.pon:4: it did not panic, as `#[should_panic]` wants\n"), "{}", r.out);
    assert!(r.out.ends_with("FAILED: 0 passed, 13 failed, 1 ignored, 11 skipped (passed before, nothing they use changed)\n"), "{}", r.out);
}

/// The same for tests that catch panics, or have threads that panic.
#[test]
fn tests_with_other_panics() {
    let e = Env::new();
    e.write("a.rs", r#"
use std::{panic::catch_unwind, thread::spawn};
#[test] fn ok_caught() { assert!(catch_unwind(|| panic!("z")).is_err()); }
#[test] fn ok_joined() { assert!(spawn(|| panic!("z")).join().is_err()); }
#[test] #[should_panic(expected = "boom")] fn ok_text() { panic!("boom"); }
#[test] #[should_panic(expected = "boom")] fn ok_late() { let _ = spawn(|| panic!("in")).join(); panic!("boom"); }
#[test] #[should_panic(expected = "is 1 but")] fn ok_index() { let v = vec![1]; let i = v.len(); let _ = catch_unwind(|| panic!("in")); v[i]; }
#[test] #[should_panic(expected = "divide")] fn ok_zero() { let n = "x".len() - 1; println!("{}", 1 / n); }
#[test] #[should_panic(expected = "a1b")] fn ok_made() { let n = 1; panic!("a{n}b"); }
#[test] #[should_panic(expected = "in")] fn failed_early() { let _ = catch_unwind(|| panic!("in")); panic!("boom"); }
#[test] #[should_panic] fn failed_caught() { let _ = catch_unwind(|| panic!("z")); }
#[test] fn failed_after() { let _ = catch_unwind(|| panic!("z")); assert!(1 > 2); }
fn main() {}
"#);
    let r = e.pon("test --json --no-daemon a.rs");
    let tests: Vec<&str> = r.out.lines().filter(|l| l.starts_with("{\"type\":\"test\"")).collect();
    assert_eq!(tests.len(), 10, "{}", r.out);
    for l in tests { assert!(l.contains("\"name\":\"ok_") == l.contains("\"status\":\"passed\""), "{l}") }
}

#[test]
fn endless_test_output_is_cut() {
    let e = Env::new();
    // Many lines, by calling a function that calls a function and so on.
    let mut src = String::from("fn f0() {\n    println!(\"0123456789012345678901234567890123456789\");\n}\n");
    for i in 1..14 { src += &format!("fn f{i}() {{\n    f{0}();\n    f{0}();\n}}\n", i - 1); }
    src += "#[test]\nfn t() {\n    f13();\n    assert!(false);\n}\n";
    e.write("t.pon", &src);
    let r = e.pon("test t.pon");
    assert_eq!(r.code, Some(1));
    assert!(r.out.len() < 40_000 && r.out.contains("bytes left out"), "{} bytes", r.out.len());
}

#[test]
fn clients_starting_together_share_one_background_process() {
    let e = Env::new();
    e.write("a.pon", HELLO);
    std::thread::scope(|s| for _ in 0..12 { s.spawn(|| assert_eq!(e.pon("run a.pon").out, "hello\n")); });
    e.daemon();
    assert!(e.pon("run a.pon --time").err.contains("(background process)"));
}

#[test]
fn stale_socket_is_replaced() {
    let e = Env::new();
    e.write("a.pon", HELLO);
    e.pon("run a.pon");
    let old = e.daemon();
    kill("-KILL", old);
    until("it to die", || e.daemons().is_empty());
    assert!(names(&e.sockets).iter().any(|n| n.ends_with(".sock")), "the socket should be left behind");
    let r = e.pon("run a.pon --time");
    assert!(r.out == "hello\n" && r.err.contains("(background process)"), "{r:?}");
    assert_ne!(e.daemon(), old);
}

#[test]
fn lost_socket_file_is_survived() {
    let e = Env::new();
    e.write("a.pon", HELLO);
    e.pon("run a.pon");
    for n in names(&e.sockets) { fs::remove_file(e.sockets.join(n)).unwrap(); }
    assert_eq!(e.pon("run a.pon").out, "hello\n");
    for p in e.daemons() { kill("-TERM", p); }
}

#[test]
fn interrupting_the_command_kills_the_program() {
    // Shells start background jobs with SIGINT ignored, and children inherit
    // that, so without this the test would wait forever in such a job.
    unsafe extern "C" {
        fn signal(sig: i32, handler: usize) -> usize;
    }
    const SIGINT: i32 = 2;
    const SIG_DFL: usize = 0;
    unsafe { signal(SIGINT, SIG_DFL) };
    let e = Env::new();
    e.write("loop.pon", FOREVER);
    for sig in ["-INT", "-KILL"] {
        let mut c = e.cmd("run loop.pon").stdout(Stdio::null()).spawn().unwrap();
        until("the background process", || !e.daemons().is_empty());
        let program = e.program();
        kill(sig, c.id() as i32);
        c.wait().unwrap();
        until("the program to die", || !alive(program));
    }
    // The same while tests run, and in direct mode.
    e.write("t.pon", "#[test]\nfn t() {\n    loop {}\n}\n");
    let mut c = e.cmd("test t.pon").stdout(Stdio::null()).spawn().unwrap();
    let program = e.program();
    kill("-INT", c.id() as i32);
    c.wait().unwrap();
    until("the test to die", || !alive(program));
    for args in ["run loop.pon --no-daemon", "test t.pon --no-daemon"] {
        let mut c = e.cmd(args).stdout(Stdio::null()).spawn().unwrap();
        let mut kid = vec![];
        until("the program", || { kid = pids(&["-P", &c.id().to_string()]); !kid.is_empty() });
        kill("-TERM", c.id() as i32);
        c.wait().unwrap();
        until("the program to die", || !alive(kid[0]));
    }
    e.daemon();
}

#[test]
fn crash_while_a_program_runs() {
    let e = Env::new();
    e.write("loop.pon", FOREVER);
    let c = e.cmd("run loop.pon").stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
    until("the background process", || !e.daemons().is_empty());
    let program = e.program();
    kill("-KILL", e.daemon());
    let r = finish(c);
    assert_eq!(r.code, Some(2));
    assert!(r.err.contains("run it again"), "{r:?}");
    until("the program to die", || !alive(program));
}

#[test]
fn crash_before_the_answer_means_doing_it_directly() {
    let mut e = Env::new();
    // The path of a socket has room for 103 bytes only, and the folder for temporary files can be as long as that.
    e.sockets = Path::new("/tmp").canonicalize().unwrap().join(format!("{}s", e.root.file_name().unwrap().display()));
    e.write("a.pon", HELLO);
    e.pon("run a.pon");
    kill("-KILL", e.daemon());
    until("it to die", || e.daemons().is_empty());
    let sock = names(&e.sockets).into_iter().find(|n| n.ends_with(".sock")).unwrap();
    let sock = e.sockets.join(sock);
    fs::remove_file(&sock).unwrap();
    let l = UnixListener::bind(&sock).unwrap();
    // Answers with half a result and hangs up. (Reading the request here with a
    // plain `read` would leak the descriptors that come with it.)
    let t = std::thread::spawn(move || {
        let (mut s, _) = l.accept().unwrap();
        s.write_all(b"O\x05\0\0\0wrongX\x04\0").unwrap();
        std::thread::sleep(Duration::from_millis(100));
    });
    let r = e.pon("run a.pon --time");
    assert_eq!((r.code, &*r.out), (Some(0), "hello\n"));
    assert!(r.err.contains("no background process: it gave no answer"), "{}", r.err);
    t.join().unwrap();
}

#[test]
fn a_program_killed_by_a_signal() {
    let e = Env::new();
    e.write("deep.pon", "fn f() {\n    f();\n}\n\nfn main() {\n    f();\n}\n\n#[test]\nfn t() {\n    f();\n}\n");
    let r = e.pon("run deep.pon");
    assert_eq!(r, e.pon("run deep.pon --no-daemon"));
    // From the second run on a process that was started ahead takes the program.
    for _ in 0..3 { assert_eq!(r, e.pon("run deep.pon")); }
    assert!(matches!(r.code, Some(138 | 139)) && r.err.contains("stack overflow"), "{r:?}");
    let t = e.pon("test deep.pon");
    assert!(t.code == Some(1) && t.out.contains("FAILED t at deep.pon:10: the program was killed by signal"), "{t:?}");
}

/// Every finished line is out at once, as with Rust: a crash loses nothing,
/// and with one file for both streams the order is right.
#[test]
fn printed_lines_come_out_at_once() {
    let e = Env::new();
    e.write("crash.pon", "fn f(a: u64) -> u64 {\n    f(a + 1) + 1\n}\n\nfn main() {\n    println!(\"before\");\n    println!(\"{}\", f(1));\n}\n");
    e.write("panic.pon", "fn main() {\n    println!(\"first\");\n    assert!(false);\n}\n");
    for build in ["build crash.pon -o crash", "build panic.pon -o panic"] { assert_eq!(e.pon(build).code, Some(0)); }
    let exe = |name: &str| { let mut c = Command::new(e.path(name)); c.current_dir(e.root.join("work")); c };
    for (how, mut c) in [("run", e.cmd("run crash.pon")), ("alone", e.cmd("run crash.pon --no-daemon")), ("built", exe("crash"))] {
        let r = finish(c.stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap());
        assert!(r.code != Some(0) && r.out == "before\n", "{how}: {r:?}");
    }
    for (how, mut c) in [("run", e.cmd("run panic.pon")), ("alone", e.cmd("run panic.pon --no-daemon")), ("built", exe("panic"))] {
        let f = fs::File::create(e.path("both")).unwrap();
        let r = finish(c.stdout(f.try_clone().unwrap()).stderr(f).spawn().unwrap());
        let text = fs::read_to_string(e.path("both")).unwrap();
        assert!(r.code == Some(101) && text.starts_with("first\npanicked at"), "{how}: {text}");
    }
}

#[test]
fn a_running_program_blocks_nobody() {
    let e = Env::new();
    e.write("loop.pon", FOREVER);
    e.write("a.pon", HELLO);
    e.pon("check a.pon");
    let mut c = e.cmd("run loop.pon").stdout(Stdio::null()).spawn().unwrap();
    let program = e.program();
    let start = Instant::now();
    // `finish` waits for end of file, so this also shows that the endless
    // program has not kept anyone else's pipe open.
    for _ in 0..10 { assert_eq!(e.pon("run a.pon").out, "hello\n"); }
    assert!(start.elapsed() < Duration::from_secs(5));
    assert!(alive(program) && c.try_wait().unwrap().is_none());
    assert_eq!(e.pon("stop").out, "stopped 1 background process\n");
    assert_eq!(c.wait().unwrap().code(), Some(2));
    assert!(!alive(program));
    assert_eq!(e.pon("stop").out, "no background process was running\n");
}

#[test]
fn a_pipe_open_during_the_first_command_is_not_kept() {
    let e = Env::new();
    e.write("a.pon", HELLO);
    // Descriptor 9 is a copy of the pipe we read; the new background process must drop it.
    let out = Command::new("sh").arg("-c").arg(format!("exec 9>&1; '{}' run a.pon", e.exe.display()))
        .current_dir(e.root.join("work")).env("PON_SOCKET_DIR", &e.sockets).env("PON_IDLE_MS", "60000")
        .stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
    let start = Instant::now();
    assert_eq!(finish(out).out, "hello\n");
    assert!(start.elapsed() < Duration::from_secs(5));
    e.daemon();
}

#[test]
fn idle_background_process_exits_and_cleans_up() {
    let mut e = Env::new();
    e.idle_ms = 300;
    e.write("a.pon", HELLO);
    e.pon("run a.pon");
    until("it to exit", || e.daemons().is_empty());
    assert_eq!(names(&e.sockets), [""; 0]);
    assert_eq!(e.pon("run a.pon").out, "hello\n");
}

#[test]
fn a_rebuilt_compiler_gets_its_own_background_process() {
    let mut e = Env::new();
    let built = e.exe.clone();
    e.exe = e.root.join("pon");
    fs::copy(&built, &e.exe).unwrap();
    e.write("a.pon", HELLO);
    e.pon("run a.pon");
    let old = e.daemon();
    let tmp = e.root.join("pon.new");
    fs::copy(&built, &tmp).unwrap();
    fs::rename(&tmp, &e.exe).unwrap();
    let r = e.pon("run a.pon --time");
    assert!(r.out == "hello\n" && r.err.contains("(2 of 2 functions)") && r.err.contains("(background process)"), "{r:?}");
    let now = e.daemons();
    assert!(now.len() == 2 && now.contains(&old), "{now:?}");
    assert_eq!(e.pon("stop").out, "stopped 2 background processes\n");
}

#[test]
fn an_open_socket_directory_is_refused() {
    let e = Env::new();
    e.write("a.pon", HELLO);
    fs::create_dir(&e.sockets).unwrap();
    fs::set_permissions(&e.sockets, fs::Permissions::from_mode(0o755)).unwrap();
    let r = e.pon("run a.pon --time");
    assert!(r.out == "hello\n" && r.err.contains("only you can access"), "{r:?}");
    assert_eq!(names(&e.sockets), [""; 0]);
    fs::set_permissions(&e.sockets, fs::Permissions::from_mode(0o700)).unwrap();
    e.pon("run a.pon");
    e.daemon();
    assert_eq!(fs::metadata(&e.sockets).unwrap().mode() & 0o777, 0o700);
}

#[test]
fn a_long_socket_directory_works() {
    let mut e = Env::new();
    let deep = e.root.join("d".repeat(120));
    fs::create_dir(&deep).unwrap();
    e.sockets = deep.join("s");
    e.write("a.pon", HELLO);
    let r = e.pon("run a.pon --time");
    assert!(r.out == "hello\n" && r.err.contains("(background process)"), "{r:?}");
}

#[test]
fn a_slow_reader_gets_everything_and_blocks_nobody() {
    let e = Env::new();
    e.write("a.pon", HELLO);
    let bad: String = (0..20_000).map(|i| format!("fn f{i}() {{\n    1 + true;\n}}\n")).collect();
    e.write("bad.pon", &bad);
    let c = e.cmd("check bad.pon --json").stdout(Stdio::piped()).spawn().unwrap();
    std::thread::sleep(Duration::from_millis(300));
    assert_eq!(e.pon("run a.pon").out, "hello\n");
    let r = finish(c);
    assert_eq!((r.code, r.out.lines().count()), (Some(1), 20_000));
    // A stopped command does not read its answer at all.
    let c = e.cmd("check bad.pon --json").stdout(Stdio::piped()).spawn().unwrap();
    kill("-STOP", c.id() as i32);
    assert_eq!(e.pon("run a.pon").out, "hello\n");
    kill("-CONT", c.id() as i32);
    assert_eq!(finish(c).out.lines().count(), 20_000);
}

#[test]
fn source_from_a_pipe() {
    let e = Env::new();
    let mut c = e.cmd("run /dev/stdin").stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
    c.stdin.take().unwrap().write_all(HELLO.as_bytes()).unwrap();
    assert_eq!(finish(c).out, "hello\n");
}

/// A regular file can come in through a descriptor too. In the background process the
/// same name would refer to a different file, and on macOS reopening it shares the offset.
#[test]
fn source_from_a_redirected_file() {
    let e = Env::new();
    for (name, mode) in [("/dev/stdin", "--time"), ("/dev/fd/0", "--no-daemon")] {
        let run = |cmd: &str, text: &str| {
            e.write("input.rs", text);
            let input = fs::File::open(e.path("input.rs")).unwrap();
            finish(e.cmd(&format!("{cmd} {name} {mode}")).stdin(input).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap())
        };
        let good = run("run", HELLO);
        assert_eq!(good.out, "hello\n", "{good:?}");
        if mode == "--time" { assert!(good.err.contains("(background process)"), "{good:?}") }
        let bad = run("check", "fn main() { let x: i32 = false; }");
        assert_eq!(bad.code, Some(1), "{bad:?}");
    }
}

#[test]
fn more_files_than_are_remembered() {
    let e = Env::new();
    for round in 0..2 {
        for i in 0..40 {
            let name = format!("f{i}.pon");
            if round == 0 { e.write(&name, &HELLO.replace("hello", &name)); }
            assert_eq!(e.pon(&format!("run {name}")).out, format!("{name}\n"));
        }
    }
    e.daemon();
}

#[test]
fn bad_usage_and_help() {
    let e = Env::new();
    for args in ["fly", "run", "run a.pon --fast", "run a.pon b.pon"] {
        let r = e.pon(args);
        assert!(r.code == Some(2) && r.out.is_empty() && r.err.contains("pon help"), "{r:?}");
    }
    let j = e.pon("run --json");
    assert!(j.code == Some(2) && j.err.is_empty() && j.out.starts_with("{\"type\":\"error\",\"code\":\"usage\""));
    let h = e.pon("help");
    assert!(h.code == Some(0) && h.err.is_empty() && h.out.lines().all(|l| l.chars().count() <= 110));
    // No other file is taken for one whose name is not Unicode.
    e.write("x\u{fffd}.pon", HELLO);
    let odd: &std::ffi::OsStr = std::os::unix::ffi::OsStrExt::from_bytes(b"x\xff.pon");
    let with = |before: &str, after: &[&str]| finish(e.cmd(before).arg(odd).args(after).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap());
    for (before, after) in [("run", &[][..]), ("check", &[]), ("test", &[]), ("build -o --", &[]), ("build -o a -o --", &[]), ("build", &["--"]), ("run", &["--", "a"])] {
        let r = with(before, after);
        assert!(r.code == Some(2) && r.out.is_empty() && r.err.contains("not valid Unicode"), "{before} {after:?} {r:?}");
    }
    let r = with("build -o -- --json", &[]);
    assert!(r.code == Some(2) && r.err.is_empty() && r.out.starts_with("{\"type\":\"error\",\"code\":\"usage\""), "{r:?}");
    assert!(!e.path("--").exists() && !e.path("a").exists());
    // The output may have any name, if the disk allows it; on a Mac it does not.
    let r = with("build x\u{fffd}.pon -o", &[]);
    assert_eq!((r.code, e.path("").join(odd).exists()), if cfg!(target_os = "linux") { (Some(0), true) } else { (Some(2), false) }, "{r:?}");
    assert_eq!(fs::read_to_string(e.path("x\u{fffd}.pon")).unwrap(), HELLO);
    e.write("latin1.pon", "");
    fs::write(e.path("latin1.pon"), b"// caf\xe9\nfn main() {}\n").unwrap();
    let r = e.pon("check latin1.pon --json");
    assert!(r.code == Some(1) && r.out.contains("\"code\":\"invalid-utf8\"") && r.out.contains("\"start\":6,"), "{r:?}");
}

#[test]
fn fifo_source_is_opened_once() {
    let e = Env::new();
    e.write("warm.pon", HELLO);
    assert_eq!(e.pon("run warm.pon").out, "hello\n");
    let fifo = e.path("src.fifo");
    assert!(Command::new("mkfifo").arg(&fifo).status().unwrap().success());
    let writer_path = fifo.clone();
    let writer = std::thread::spawn(move || {
        fs::write(&writer_path, "fn main() { println!(\"OK\"); }\n").unwrap();
    });
    let r = e.pon("run src.fifo");
    writer.join().unwrap();
    assert_eq!((r.code, &*r.out), (Some(0), "OK\n"), "{r:?}");
}

#[test]
fn small_stack_limit_works() {
    let e = Env::new();
    e.write("a.pon", HELLO);
    assert_eq!(e.pon("run a.pon").out, "hello\n");
    let out = Command::new("/bin/sh")
        .args(["-c", "ulimit -s 128 && exec \"$1\" run a.pon", "sh"])
        .arg(&e.exe)
        .current_dir(e.root.join("work"))
        .env("PON_SOCKET_DIR", &e.sockets)
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(0), "stderr: {}", String::from_utf8_lossy(&out.stderr));
    assert_eq!(out.stdout, b"hello\n");
}

#[test]
fn build_dash_o_help_prints_help() {
    let e = Env::new();
    e.write("a.pon", HELLO);
    assert_eq!(e.pon("run a.pon").out, "hello\n");
    let r = e.pon("build a.pon -o --help");
    assert_eq!(r.code, Some(0), "{r:?}");
    assert!(r.out.contains("USAGE"), "{r:?}");
    assert!(!e.path("--help").exists(), "must not create a file named --help");
}

#[test]
fn small_fsize_limit_keeps_daemon_alive() {
    let e = Env::new();
    e.write("a.pon", HELLO);
    // 2048 * 512 bytes = 1 MiB RLIMIT_FSIZE.
    let out = Command::new("/bin/sh")
        .args(["-c", "ulimit -f 2048 && \"$1\" run a.pon && \"$1\" run a.pon --time", "sh"])
        .arg(&e.exe)
        .current_dir(e.root.join("work"))
        .env("PON_SOCKET_DIR", &e.sockets)
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(0), "stderr: {}", String::from_utf8_lossy(&out.stderr));
    assert_eq!(out.stdout, b"hello\nhello\n");
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(err.contains("(background process)"), "daemon did not stay alive: {err}");
    e.daemon();
}

#[test]
fn version_into_closed_pipe_reports_error_and_exits_2() {
    let e = Env::new();
    // Real broken pipe (EPIPE): close read end before `pon --version` writes to stdout.
    let out = Command::new("/usr/bin/python3")
        .args([
            "-c",
            "import os, subprocess, sys; r, w = os.pipe(); os.close(r); p = subprocess.run([sys.argv[1], '--version'], stdout=w, stderr=subprocess.PIPE); os.close(w); sys.stderr.buffer.write(p.stderr); sys.exit(p.returncode)",
        ])
        .arg(&e.exe)
        .env("PON_SOCKET_DIR", &e.sockets)
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(2), "err={:?}", String::from_utf8_lossy(&out.stderr));
    assert!(String::from_utf8_lossy(&out.stderr).contains("error[internal-error]"), "err={:?}", String::from_utf8_lossy(&out.stderr));
}

#[test]
fn stop_and_continue_running_program() {
    let e = Env::new();
    e.write("a.pon", "fn main() {\n    let mut s: u64 = 0;\n    let mut i: u64 = 0;\n    while i < 80_000_000 { s = s.wrapping_add(i); i += 1; }\n    println!(\"{s}\");\n}\n");
    assert_eq!(e.pon("run a.pon").code, Some(0));
    let c = e.cmd("run a.pon").stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
    std::thread::sleep(Duration::from_millis(20));
    kill("-TSTP", c.id() as i32);
    std::thread::sleep(Duration::from_millis(50));
    kill("-CONT", c.id() as i32);
    let r = finish(c);
    assert_eq!(r.code, Some(0), "{r:?}");
    assert!(!r.out.is_empty(), "{r:?}");
}

/// The process that waits for the next program must not hold up anything, even when stopped.
#[test]
fn a_stopped_runner_blocks_nothing() {
    let e = Env::new();
    e.write("a.pon", "fn main() {\n    println!(\"hello\");\n}\n\n#[test]\nfn t() {}\n");
    for next in ["run a.pon", "test a.pon", "stop"] {
        assert_eq!(e.pon("run a.pon").code, Some(0));
        kill("-STOP", e.program());
        assert_eq!(e.pon(next).code, Some(0), "{next}");
    }
}

#[test]
fn arguments_and_environment_belong_to_the_invocation() {
    let e = Env::new();
    e.write("args.pon", r#"use std::env;
fn main() {
    assert_eq!(env::args().len(), 4);
    assert_eq!(env::args().nth(2).unwrap(), "");
    assert!(env::var("PON_MISSING_TEST_KEY").is_err());
    println!("{} {:?}", env::var("PON_TEST_KEY").unwrap(), env::args().skip(1).collect::<Vec<String>>());
}"#);
    for mode in ["", " --release"] {
        assert_eq!(e.pon(&format!("build{mode} args.pon -o args")).code, Some(0));
        for (i, mut cmd) in [e.cmd(&format!("run{mode} --no-daemon args.pon --")),
            e.cmd(&format!("run{mode} args.pon --")), e.cmd(&format!("run{mode} args.pon --")),
            Command::new(e.path("args"))].into_iter().enumerate() {
            let out = cmd.args(["a b", "", "--help"]).env("PON_TEST_KEY", i.to_string()).env_remove("PON_MISSING_TEST_KEY").output().unwrap();
            assert!(out.status.success(), "{out:?}");
            assert_eq!(String::from_utf8(out.stdout).unwrap(), format!("{i} [\"a b\", \"\", \"--help\"]\n"));
        }
    }
}

/// The background process has hardly any environment itself.
#[test]
fn tests_find_the_environment_of_the_invocation() {
    let e = Env::new();
    e.write("t.pon", r#"
#[test]
fn t() {
    let args: Vec<String> = std::env::args().collect();
    let (dir, home) = (std::env::current_dir().unwrap(), std::env::var("HOME"));
    assert!(false, "{:?} {args:?} {dir:?} {home:?} {}", std::env::var("CHECK_ME").ok(), std::env::vars().count());
}
"#);
    let test = |value: &str, args: &str| finish(e.cmd(args).env("CHECK_ME", value).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap());
    for value in ["one", "two \n é"] {
        let r = test(value, "test t.pon");
        assert_eq!(r, test(value, "test t.pon --no-daemon"));
        assert!(r.out.contains(&format!("Some({value:?}) [\"t.pon\"]")), "{r:?}");
    }
    e.daemon();
}

/// Tests of the same source, which passed before (xl10).
#[test]
fn tests_that_look_outside_run_again() {
    let e = Env::new();
    e.write("t.pon", "#[test]\nfn pure() {}\n#[test]\nfn t() { assert_eq!(std::fs::read_to_string(\"data\").unwrap(), std::env::var(\"CHECK_ME\").unwrap()); }\n");
    let test = |value: &str| finish(e.cmd("test t.pon").env("CHECK_ME", value).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap());
    e.write("data", "one");
    assert_eq!(test("one").out, "ok: 2 passed, 0 failed\n");
    assert_eq!(test("one").out, "ok: 1 passed, 0 failed, 1 skipped (passed before, nothing they use changed)\n");
    assert_eq!(test("two").code, Some(1));
    assert_eq!(test("one").code, Some(0));
    e.write("data", "two");
    assert_eq!(test("one").code, Some(1));
    assert_eq!(test("two").code, Some(0));
    e.daemon();
}

const SKIPPED: &str = "ok: 0 passed, 0 failed, 1 skipped (passed before, nothing they use changed)\n";

/// The old text is still tested when the new one is there (xy30).
#[test]
fn a_test_that_passed_with_other_attributes_runs_again() {
    let e = Env::new();
    let red = "#[test]\n#[should_panic(expected = \"red\")]\nfn a() { panic!(\"red\"); }\n";
    let slow = "#[test]\nfn slow() { std::fs::write(\"started\", \"1\").unwrap(); std::thread::sleep(std::time::Duration::from_millis(1500)); }\n";
    e.write("t.pon", &format!("{red}{slow}"));
    let old = e.cmd("test t.pon").stdout(Stdio::piped()).spawn().unwrap();
    until("the test to start", || e.path("started").exists());
    e.write("t.pon", &red.replace("(expected = \"red\")", "(expected = \"bad\")"));
    assert_eq!(e.pon("test t.pon").code, Some(1));
    assert_eq!(finish(old).out, "ok: 2 passed, 0 failed\n");
    assert_eq!(e.pon("test t.pon").code, Some(1));
    e.write("t.pon", red);
    assert_eq!(e.pon("test t.pon").out, SKIPPED);
    e.write("t.pon", &red.replace("#[should_panic(expected = \"red\")]\n", ""));
    assert_eq!(e.pon("test t.pon").code, Some(1));
    e.daemon();
}

/// (xy31)
#[test]
fn a_test_that_passed_with_other_limits_runs_again() {
    let e = Env::new();
    e.write("t.pon", "#[test]\nfn a() { let mut i = 0u64; while i < 100_000_000 { i += 1; } assert_eq!(i, 100_000_000); }\n");
    assert_eq!(e.pon("test t.pon").out, "ok: 1 passed, 0 failed\n");
    let r = e.pon("test t.pon --timeout 0.001");
    assert!(r.code == Some(1) && r.out.contains("still running after 0.001 s"), "{r:?}");
    for more in ["", " --timeout 10", " --timeout 11"] { assert_eq!(e.pon(&format!("test t.pon{more}")).out, SKIPPED); }
    assert_eq!(e.pon("test t.pon --timeout 9").out, "ok: 1 passed, 0 failed\n");
    let limited = || {
        let sh = format!("ulimit -S -n 100; exec '{}' test t.pon", e.exe.display());
        finish(Command::new("sh").args(["-c", &sh]).current_dir(e.root.join("work")).env("PON_SOCKET_DIR", &e.sockets).env("PON_IDLE_MS", "60000")
            .stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap()).out
    };
    assert_eq!(limited(), "ok: 1 passed, 0 failed\n");
    assert_eq!(limited(), SKIPPED);
    e.daemon();
}

/// The first one left something behind already (xy29).
#[test]
fn tests_that_were_interrupted_do_not_start_again() {
    let e = Env::new();
    e.write("t.pon", "use std::io::Write;\n#[test]\nfn t() {\n    std::fs::File::options().create(true).append(true).open(\"ran\").unwrap().write_all(b\"x\").unwrap();\n    std::thread::sleep(std::time::Duration::from_secs(3));\n}\n");
    let why = "the background process stopped while tests were running, so there is no result; run it again";
    for (json, how) in [("", "stop"), (" --json", "-KILL")] {
        let _ = fs::remove_file(e.path("ran"));
        let c = e.cmd(&format!("test t.pon{json}")).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
        until("the test to start", || fs::read(e.path("ran")).is_ok_and(|t| !t.is_empty()));
        if how == "stop" { e.pon("stop"); } else { kill(how, e.daemon()); }
        let r = finish(c);
        assert!(r.code == Some(2) && if json.is_empty() { &r.err } else { &r.out }.contains(why), "{r:?}");
        assert_eq!(fs::read_to_string(e.path("ran")).unwrap(), "x");
        // Nobody ends the test of a background process that was killed; until it ends by itself it looks like one.
        until("the test to end", || e.daemons().is_empty());
    }
}

/// It counts how long the test took, not when somebody looks (xy33).
#[test]
fn a_test_is_too_slow_while_the_background_process_is_busy() {
    let e = Env::new();
    e.write("t.pon", "#[test]\nfn t() { std::fs::write(\"started\", \"1\").unwrap(); std::thread::sleep(std::time::Duration::from_millis(900)); }\n#[test]\nfn fast() { panic!(); }\n");
    e.pon("check t.pon");
    let d = e.daemon();
    let c = e.cmd("test t.pon --timeout 0.6").stdout(Stdio::piped()).spawn().unwrap();
    until("the test to start", || e.path("started").exists());
    std::thread::sleep(Duration::from_millis(100));
    kill("-STOP", d);
    std::thread::sleep(Duration::from_millis(1500));
    kill("-CONT", d);
    let r = finish(c);
    assert!(r.code == Some(1) && r.out.contains("FAILED t at t.pon:2: still running after 0.6 s") && r.out.contains("FAILED fast at t.pon:4: panicked"), "{r:?}");
}

#[test]
fn the_time_of_a_test_is_its_own() {
    let e = Env::new();
    e.write("t.pon", "#[test]\nfn t() { std::fs::write(\"started\", \"1\").unwrap(); std::thread::sleep(std::time::Duration::from_millis(150)); }\n");
    let many = |n: usize| (0..n).map(|i| format!("fn f{i}() -> i32 {{ {i} }}\n")).collect::<String>() + "fn main() {}\n";
    e.pon("check t.pon");
    // As much as takes long enough on this computer.
    let mut n = 50_000;
    loop {
        e.write("many.pon", &many(n));
        let start = Instant::now();
        e.pon("check many.pon");
        if start.elapsed() > Duration::from_millis(1000) { break }
        n *= 2;
        assert!(n < 10_000_000);
    }
    e.write("many.pon", &many(n + 1).replace("i32", "i64"));
    let c = e.cmd("test t.pon --json").stdout(Stdio::piped()).spawn().unwrap();
    until("the test to start", || e.path("started").exists());
    e.pon("check many.pon");
    let r = finish(c);
    let ms: f64 = r.out.split_once("\"ms\":").unwrap().1.split(',').next().unwrap().parse().unwrap();
    assert!(r.code == Some(0) && (149.0..700.0).contains(&ms), "{r:?}");
}

#[test]
fn shared_input_and_buffered_output() {
    let e = Env::new();
    e.write("stream.pon", r#"use std::io::{self, Write, BufRead};
fn main() -> io::Result<()> {
    let mut first = String::from("prefix");
    let n = io::stdin().read_line(&mut first)?;
    let mut buf = io::BufWriter::new(io::stdout().lock());
    write!(buf, "buffer")?;
    print!("A");
    write!(io::stdout(), "B")?;
    buf.flush()?;
    writeln!(io::stdout().lock(), "{n} {first:?}")?;
    for line in io::stdin().lock().lines() { writeln!(buf, "{}", line?)?; }
    Ok(())
}"#);
    for mode in ["", " --release"] {
        assert_eq!(e.pon(&format!("build{mode} stream.pon -o stream")).code, Some(0));
        for mut cmd in [e.cmd(&format!("run{mode} --no-daemon stream.pon")), e.cmd(&format!("run{mode} stream.pon")),
                        e.cmd(&format!("run{mode} stream.pon")), Command::new(e.path("stream"))] {
            let mut child = cmd.stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
            child.stdin.take().unwrap().write_all("a\r\né\r\n\nlast".as_bytes()).unwrap();
            let out = child.wait_with_output().unwrap();
            assert!(out.status.success(), "{out:?}");
            assert_eq!(String::from_utf8(out.stdout).unwrap(), "ABbuffer3 \"prefixa\\r\\n\"\né\n\nlast\n");
        }
    }
}

#[test]
fn closed_streams() {
    use std::os::unix::process::CommandExt;
    unsafe extern "C" { fn close(fd: i32) -> i32; }
    let e = Env::new();
    for (name, body, status) in [
        ("print", r#"println!("hello");"#, 101),
        ("bytes", r#"let s = String::from("hello\n"); print!("{s}");"#, 101),
        ("write", r#"if let Err(e) = writeln!(io::stdout(), "hello") { eprintln!("{e}"); std::process::exit(42); }"#, 42),
        ("flush", r#"let mut out = io::stdout(); write!(out, "hello").unwrap(); if let Err(e) = out.flush() { eprintln!("{e}"); std::process::exit(42); }"#, 42),
    ] {
        e.write("stream.pon", &format!(r#"use std::io::{{self, Write}}; fn main() {{
            let mut s = String::new();
            assert_eq!(io::stdin().read_line(&mut s).unwrap(), 0);
            {body}
        }}"#));
        for mode in ["", " --release"] {
            assert_eq!(e.pon(&format!("build{mode} stream.pon -o stream")).code, Some(0));
            let (read, write) = std::io::pipe().unwrap();
            drop(read);
            let out = Command::new(e.path("stream")).stdin(Stdio::null()).stdout(write).output().unwrap();
            assert_eq!(out.status.code(), Some(status), "{name} {mode} {out:?}");
            assert!(String::from_utf8_lossy(&out.stderr).contains("Broken pipe (os error 32)"), "{out:?}");
            let mut cmd = Command::new(e.path("stream"));
            // SAFETY: close is async-signal-safe.
            unsafe { cmd.pre_exec(|| { close(0); close(1); close(2); Ok(()) }); }
            assert!(cmd.status().unwrap().success(), "{name} {mode}");
        }
    }
}

#[test]
fn broken_and_closed_stderr() {
    use std::io::Read;
    use std::os::unix::process::CommandExt;
    unsafe extern "C" { fn close(fd: i32) -> i32; }
    let e = Env::new();
    for (name, body, broken_code, closed_code) in [
        ("literal", r#"fn main() { eprintln!("hello stderr"); }"#, 101, 0),
        ("formatted", r#"fn main() { let x = 42; eprintln!("err {x}"); }"#, 101, 0),
        ("eprint", r#"fn main() { let s = String::from("abc\n"); eprint!("{s}"); }"#, 101, 0),
        ("panic", r#"fn main() { panic!("boom on broken stderr"); }"#, 101, 101),
        ("result_err", r#"fn main() -> Result<(), String> { Err(String::from("failed")) }"#, 1, 1),
    ] {
        e.write("err.pon", body);
        for mode in ["", " --release"] {
            assert_eq!(e.pon(&format!("build --no-daemon{mode} err.pon -o err")).code, Some(0), "{name} {mode}");
            let (read, write) = std::io::pipe().unwrap();
            drop(read);
            let status = Command::new(e.path("err")).stdin(Stdio::null()).stderr(write).status().unwrap();
            assert_eq!(status.code(), Some(broken_code), "broken {name} {mode} {status:?}");
            let mut cmd = Command::new(e.path("err"));
            // SAFETY: close is async-signal-safe.
            unsafe { cmd.pre_exec(|| { close(2); Ok(()) }); }
            let status = cmd.stdin(Stdio::null()).status().unwrap();
            assert_eq!(status.code(), Some(closed_code), "closed {name} {mode} {status:?}");
        }
    }
    // Partial writes: > 200 KB through a pipe must arrive intact.
    e.write("big.pon", r#"fn main() { let s = "a".repeat(250_000); eprint!("{s}"); }"#);
    for mode in ["", " --release"] {
        assert_eq!(e.pon(&format!("build --no-daemon{mode} big.pon -o big")).code, Some(0));
        let (mut read, write) = std::io::pipe().unwrap();
        let mut child = Command::new(e.path("big")).stdin(Stdio::null()).stderr(write).spawn().unwrap();
        let mut got = Vec::new();
        read.read_to_end(&mut got).unwrap();
        let status = child.wait().unwrap();
        assert!(status.success(), "{mode} {status:?}");
        assert_eq!(got.len(), 250_000, "{mode}");
        assert!(got.iter().all(|&b| b == b'a'), "{mode}");
    }
    // Programs that never use eprint must not carry write_stderr.
    e.write("plain.pon", r#"fn main() { println!("hi"); }"#);
    assert_eq!(e.pon("build --no-daemon plain.pon -o plain").code, Some(0));
    let nm = Command::new("nm").arg(e.path("plain")).output().unwrap();
    let syms = String::from_utf8_lossy(&nm.stdout);
    assert!(!syms.contains("write_stderr"), "unexpected write_stderr in plain binary:\n{syms}");
}

#[test]
fn io_error_debug_on_directory() {
    let e = Env::new();
    e.write("dir.pon", r#"use std::io::Read;
fn main() {
    let mut s = String::new();
    let err = std::io::stdin().read_to_string(&mut s).unwrap_err();
    println!("{err:?}");
}"#);
    let want = format!("{:?}\n", std::io::Error::from_raw_os_error(21));
    for mode in ["", " --release"] {
        assert_eq!(e.pon(&format!("build --no-daemon{mode} dir.pon -o dir")).code, Some(0), "{mode}");
        let dir = std::fs::File::open(e.path(".")).unwrap();
        let out = Command::new(e.path("dir")).stdin(Stdio::from(dir)).output().unwrap();
        assert!(out.status.success(), "{mode} {out:?}");
        assert_eq!(String::from_utf8_lossy(&out.stdout), want, "{mode}");
    }
}

#[test]
fn buffered_bytes() {
    let e = Env::new();
    e.write("bytes.pon", r#"use std::io::{self, Write, BufWriter};
fn main() -> io::Result<()> {
    let mut w = BufWriter::new(BufWriter::new(io::stdout()));
    w.write_all(&[255u8, 0, 1])?;
    assert_eq!(w.write(&[128u8, 10])?, 2);
    Ok(())
}"#);
    for mode in ["", " --release"] {
        assert_eq!(e.pon(&format!("build{mode} bytes.pon -o bytes")).code, Some(0));
        let out = Command::new(e.path("bytes")).output().unwrap();
        assert!(out.status.success(), "{out:?}");
        assert_eq!(out.stdout, [255, 0, 1, 128, 10]);
    }
}

/// Exercise both scalar registers and the by-address aggregate ABI. Make the
/// receiver and the ordinary argument come from the same computed reference.
#[test]
fn computed_copy_arguments() {
    let e = Env::new();
    for n in [1, 2, 3, 4, 5, 9, 17] {
        let types = "i64,".repeat(n);
        let values: String = (1..=n).map(|k| format!("{k},")).collect();
        let mut src = format!("use std::rc::Rc; use std::cell::RefCell;
            #[derive(Clone, Copy, Debug)] struct P({types});
            #[derive(Clone, Copy, Debug)] enum E {{ A(P), B }}
            impl P {{ fn get(self)->P {{ self }} }}
            impl E {{ fn get(self)->E {{ self }} }}
            fn pick<T>(v:&[T])->&T {{ &v[0] }}
            fn pass<T>(x:T)->T {{ x }}
            fn main() {{");
        for (value, method) in [(format!("P({values})"), true), (format!("E::A(P({values}))"), true),
                                (if n > 12 { "([0i64; 16],17i64)".to_string() } else { format!("({values})") }, false), (format!("[{values}]"), false)] {
            src += &format!("{{ let mut v=[{value}]; let b=Box::new(v[0]); let r=Rc::new(v[0]); let c=RefCell::new(v[0]);");
            for (expr, stars) in [("pick(&v)", "*"), ("&pick(&v)", "**"), ("&mut v[0]", "*"),
                ("v.iter().next().unwrap()", "*"), ("if v.len()==1 {pick(&v)} else {&v[0]}", "*"),
                ("match v.len(){1=>pick(&v),_=>&v[0]}", "*"), ("{pick(&v)}", "*"),
                ("b", "*"), ("r", "*"), ("c.borrow()", "*")] {
                src += &format!("println!(\"{{:?}}\",pass({stars}({expr})));");
                if method { src += &format!("println!(\"{{:?}}\",({expr}).get());"); }
            }
            src += "}";
        }
        src += "}";
        e.write("args.rs", &src);
        let rust = Command::new("rustc").current_dir(e.path(".")).args(["--edition=2024","-Awarnings","args.rs","-o","reference"]).output().unwrap();
        assert!(rust.status.success(), "{}", String::from_utf8_lossy(&rust.stderr));
        let reference = Command::new(e.path("reference")).output().unwrap();
        assert!(reference.status.success());
        for mode in ["", "--release "] {
            let built = e.pon(&format!("build --no-daemon {mode}args.rs -o args"));
            assert_eq!(built.code, Some(0), "{n} {mode} {}", built.err);
            let got = Command::new(e.path("args")).output().unwrap();
            assert!(got.status.success(), "{n} {mode} {got:?}");
            assert_eq!(String::from_utf8_lossy(&got.stdout), String::from_utf8_lossy(&reference.stdout), "{n} {mode}");
        }
    }
}

#[test]
fn repaired_generic_call() {
    let e = Env::new();
    let good = "fn twice(f:impl Fn(i32)->i32)->i32{f(f(1))} fn main(){println!(\"{}\",twice(|x|x+1));}";
    for command in ["check", "run", "test"] {
        for (src, code) in [(good.to_owned(), 0), (good.replace("f(1)", "f(1u8)"), 1), (good.to_owned(), 0)] {
            e.write("repair.pon", &src);
            let warm = e.pon(&format!("{command} repair.pon"));
            let cold = e.pon(&format!("{command} --no-daemon repair.pon"));
            assert_eq!(warm.code, Some(code), "{command} {src}: {}", warm.err);
            assert_eq!(warm.code, cold.code);
            if command != "test" { assert_eq!(warm, cold) }
        }
    }
}

#[test]
fn result_test_entry() {
    let e = Env::new();
    for body in ["Ok(())", "Err(String::from(\"failed\"))", "Ok(())"] {
        e.write("result.pon", &format!("#[test]\nfn simple() -> Result<(), String> {{ {body} }}\nfn main() {{}}\n"));
        for more in ["", " --no-daemon"] {
            let r = e.pon(&format!("test result.pon{more}"));
            assert_eq!(r.code, Some(if body.starts_with("Ok") { 0 } else { 1 }), "{r:?}");
            assert!(!r.out.contains("signal"), "{r:?}");
        }
    }
}

#[test]
fn macro_test_and_panic_site() {
    let e = Env::new();
    for value in [1,2,1] {
        e.write("m.rs", &format!("macro_rules! test_it {{ ($v:expr)=>{{#[test] fn generated(){{assert_eq!($v,1);}}}} }}\ntest_it!({value});\n"));
        for more in ["", " --no-daemon"] {
            let r = e.pon(&format!("test m.rs{more}"));
            assert_eq!(r.code, Some(if value==1 {0} else {1}), "{r:?}");
        }
    }
    e.write("m.rs", "macro_rules! die { () => {panic!(\"bad\")} }\nfn main(){die!()}");
    for more in ["", " --release"] {
        let r = e.pon(&format!("run m.rs{more}"));
        assert_eq!(r.code, Some(101), "{r:?}");
        assert!(r.err.contains("m.rs:2:11"), "{r:?}");
    }
    e.write("m.rs", "macro_rules! pass { ($e:expr) => {$e} }\nfn main(){pass!(\n    panic!(\"bad\")\n)}");
    for more in ["", " --release"] {
        let r = e.pon(&format!("run m.rs{more}"));
        assert_eq!(r.code, Some(101), "{r:?}");
        assert!(r.err.contains("m.rs:3:5"), "{r:?}");
    }
}

/// Exercise matching and substitution with different delimiters, values and
/// repetition lengths. Keep each source independent, including the failures.
#[test]
#[ignore = "600 rustc invocations"]
fn macro_oracle() {
    let e = Env::new();
    let table = include_str!("../../pon_front/tests/features/macros.txt");
    let mut count = 0;
    let rows: Vec<_> = table.lines().filter(|l| !l.is_empty() && !l.starts_with("//")).collect();
    for (index,row) in rows.iter().enumerate() {
        let (_,src) = row.split_once(" | ").unwrap();
        let variants = 300 / rows.len() + usize::from(index < 300 % rows.len());
        for i in 0..variants {
            let name = src.split_once("macro_rules! ").unwrap().1.split_whitespace().next().unwrap();
            let renamed = format!("probe_{i}_{name}");
            let mut text = src.replace(&format!("macro_rules! {name} "), &format!("macro_rules! {renamed} "))
                .replace(&format!("{name}!"), &format!("{renamed}!"));
            // Vary the outer delimiter without touching nested arguments.
            let call = format!("{renamed}!(");
            if let Some(begin) = text.rfind(&call) {
                let open = begin+call.len()-1;
                let mut depth = 0;
                for (j,c) in text[open..].char_indices() {
                    if c=='(' {depth+=1}
                    if c==')' {depth-=1}
                    if depth==0 {
                        let (left,right) = [("(",")"),("[","]")][i%2];
                        text.replace_range(open+j..open+j+1,right);
                        text.replace_range(open..open+1,left);
                        break
                    }
                }
            }
            if !text.contains("fn main") { text += " fn main(){}" }
            let n = i+2;
            text = text.replace("1+2", &format!("{n}+{i}"))
                .replace("1,2,3,", &(0..n).map(|v|format!("{v},")).collect::<String>())
                .replace("1,2;3;4,5", &format!("1,{n};{i};4,5"))
                .replace("a b c", &"a ".repeat(n))
                .replace("Some(3)", &format!("Some({n})"));
            e.write("probe.rs", &text);
            for release in [false,true] {
                let mut cmd = Command::new("rustc");
                cmd.current_dir(e.path(".")).args(["--edition=2024","-Awarnings","probe.rs","-o","reference"]);
                if release { cmd.arg("-O"); }
                let rust = cmd.output().unwrap();
                let mode = if release { "--release " } else { "" };
                let pon = e.pon(&format!("build --no-daemon {mode}probe.rs -o actual"));
                assert_eq!(pon.code, Some(if rust.status.success() {0} else {1}), "{text} {mode}\n{}\n{}",pon.err,String::from_utf8_lossy(&rust.stderr));
                if rust.status.success() {
                    let run = |name| Command::new(e.path(name)).output().unwrap();
                    let (a,b) = (run("actual"),run("reference"));
                    assert_eq!((a.status,a.stdout),(b.status,b.stdout),"{text} {mode}");
                }
            }
            count += 1;
        }
    }
    assert_eq!(count,300);
}

#[test]
fn location_macros() {
    let e = Env::new();
    let src = "macro_rules! loc {($e:expr)=>{(column!(), $e)}}\nfn main(){println!(\"{:?} {} {} {}\",loc!(column!()),column!(),line!(),file!());}";
    for extra in ["", "\n"] {
        e.write("here.rs", &format!("{extra}{src}"));
        for mode in ["", " --no-daemon", " --release"] {
            let r = e.pon(&format!("run here.rs{mode}"));
            assert_eq!(r.out, format!("(36, 41) 52 {} here.rs\n", 2+extra.len()), "{r:?}");
        }
    }
}

#[test]
fn stringify_spacing() {
    let e = Env::new();
    let words = ["a","if","fn","Self","true","1","\"a\"","'a","()","[]","{}",",",";",":","::",".","..","+","!","?","@","#","$","=","=>","<",">","&","-","*","|"];
    let mut src = String::from("fn main(){\n");
    for a in words {
        for b in words { src += &format!("println!(\"{{}}\",stringify!({a} {b}));\n"); }
    }
    src.push('}');
    e.write("spacing.rs", &src);
    let rust = Command::new("rustc").current_dir(e.path(".")).args(["--edition=2024","spacing.rs","-o","reference"]).output().unwrap();
    assert!(rust.status.success(), "{}", String::from_utf8_lossy(&rust.stderr));
    let answer = Command::new(e.path("reference")).output().unwrap();
    assert!(answer.status.success());
    let got = e.pon("run spacing.rs --no-daemon");
    assert_eq!(got.code, Some(0), "{}",got.err);
    assert_eq!(got.out.as_bytes(), answer.stdout);
}

#[test]
fn exported_macro_paths() {
    // Run as separate crates. The front-end table normally wraps each row
    // in a module and rewrites crate::, which does not fit macro_export.
    let e = Env::new();
    for src in [
        r#"mod helpers {#[macro_export] macro_rules! val {()=>{7}}} fn main(){println!("{}",crate::val!());}"#,
        r#"#[macro_export] macro_rules! inc {($x:expr)=>{$x+1}} macro_rules! add {($x:expr)=>{$crate::inc!($x)}} fn main(){println!("{}",add!(3));}"#,
    ] {
        e.write("m.rs", src);
        let rust = Command::new("rustc").current_dir(e.path(".")).args(["--edition=2024","m.rs","-o","reference"]).output().unwrap();
        assert!(rust.status.success(), "{}", String::from_utf8_lossy(&rust.stderr));
        let answer = Command::new(e.path("reference")).output().unwrap();
        for mode in ["", " --release"] {
            let got = e.pon(&format!("run m.rs{mode}"));
            assert_eq!(got.code, Some(0), "{}",got.err);
            assert_eq!(got.out.as_bytes(), answer.stdout);
        }
    }
}

#[test]
fn debug_macro() {
    let e = Env::new();
    let src = r#"macro_rules! d {($e:expr)=>{dbg!($e)}}
fn main(){let mut x=1;let y=d!({x+=1;x});let a=dbg!(x+1,Some(y),vec![1,2]);dbg!();println!("{:?}",a);}"#;
    e.write("d.rs", src);
    let rust = Command::new("rustc").current_dir(e.path(".")).args(["--edition=2024","-Awarnings","d.rs","-o","reference"]).output().unwrap();
    assert!(rust.status.success(), "{}", String::from_utf8_lossy(&rust.stderr));
    let answer = Command::new(e.path("reference")).output().unwrap();
    for mode in ["", " --release"] {
        let got = e.pon(&format!("run d.rs{mode}"));
        assert_eq!(got.code, Some(0), "{}",got.err);
        assert_eq!(got.out.as_bytes(), answer.stdout);
        assert_eq!(got.err, String::from_utf8_lossy(&answer.stderr));
    }
}

/// What goes into a function that is called again before it returns takes stack in every turn. Three functions
/// in a circle share one frame of 96 bytes, and the large arrays of their helpers stay out of it.
#[test]
fn recursion_stays_shallow_in_release() {
    let e = Env::new();
    e.write("circle.pon", "
fn big(seed: u64) -> u64 {
   let mut a = [0u64; 60];
   for i in 0..60 { a[i] = seed.wrapping_add(i as u64).wrapping_mul(3); }
   let mut s = 0u64;
   for i in 0..60 { s = s.wrapping_add(a[i]); }
   s ^ a[(seed % 60) as usize]
}
fn small(seed: u64) -> u64 { let a = [seed, 2, 3, seed ^ 7]; a[(seed % 4) as usize] }
fn big2(seed: u64) -> u64 {
   let mut a = [0u64; 60];
   for i in 0..60 { a[i] = seed.wrapping_add(i as u64).wrapping_mul(3); }
   let mut s = 0u64;
   for i in 0..60 { s = s.wrapping_add(a[i]); }
   s ^ a[(seed % 60) as usize]
}
fn small2(seed: u64) -> u64 { let a = [seed, 2, 3, seed ^ 7]; a[(seed % 4) as usize] }
fn a(n: u64) -> u64 { if n == 0 { return 1 } b(n - 1) + if n % 999 == 0 { big(n) } else { 1 } }
fn b(n: u64) -> u64 { if n == 0 { return 2 } c(n - 1) ^ if n % 999 == 1 { big2(n) } else { 1 } }
fn c(n: u64) -> u64 { if n == 0 { return 3 } a(n - 1) + small(n) }
fn main() { println!(\"{}\", a(200_000)); }
");
    let r = e.pon("run circle.pon --release --no-daemon");
    assert!(r.code == Some(0) && r.out.trim().parse::<u64>().is_ok(), "{r:?}");
}

/// More items of no size than a number can count.
#[test]
fn reserving_too_many_items_without_size_panics() {
    let e = Env::new();
    e.write("many.pon", "fn main() { let mut x = vec![(); 2]; x.reserve(usize::MAX - 2); println!(\"{}\", x.len()); x.reserve(usize::MAX - 1); }");
    for mode in ["", " --release"] {
        let r = e.pon(&format!("run many.pon --no-daemon{mode}"));
        assert!(r.code == Some(101) && r.out == "2\n" && r.err.contains("capacity overflow"), "{r:?}");
    }
}

/// The address of a place in the frame is never 0, so a cell and what `borrow` gives need no place there.
#[test]
fn cells_in_recursion_need_little_stack() {
    let e = Env::new();
    e.write("cells.pon", "
use std::cell::RefCell;
fn rec(n: usize) -> usize {
    if n == 0 { return 7; }
    let v = RefCell::new([n; 16]);
    let g = v.borrow();
    let x = rec(n - 1);
    x ^ g[0]
}
fn two(n: usize) -> usize {
    if n == 0 { return 7; }
    let v = RefCell::new([n; 16]);
    let x = two(n - 1);
    v.borrow_mut()[3] += x;
    let g = v.borrow();
    g[3] & 1023
}
fn main() { println!(\"{} {}\", rec(100_000), two(100_000)); }
");
    let r = e.pon("run cells.pon --release --no-daemon");
    assert!(r.code == Some(0) && r.out == "100007 343\n", "{r:?}");
}

#[test]
fn stdin_bytes_and_errors() {
    let e = Env::new();
    e.write("bytes.rs", r#"use std::io::{self, Read, BufRead};
fn main() -> io::Result<()> {
    let mut input = io::stdin().lock();
    let mut first = [0u8; 2];
    input.read_exact(&mut first)?;
    let mut bytes = Vec::new();
    input.read_until(10, &mut bytes)?;
    let mut rest = String::new();
    input.read_to_string(&mut rest)?;
    println!("{first:?} {bytes:?} {rest:?}");
    for code in [0, 2, 13, 21, 999] {
        let e = io::Error::from_raw_os_error(code);
        println!("{} {:?} {:?}", e, e, e.raw_os_error());
    }
    Ok(())
}"#);
    let rust = Command::new("rustc").current_dir(e.path(".")).args(["--edition=2024", "bytes.rs", "-o", "reference"]).output().unwrap();
    assert!(rust.status.success(), "{rust:?}");
    for mode in ["", " --release"] {
        let build = e.pon(&format!("build --no-daemon{mode} bytes.rs -o bytes"));
        assert_eq!(build.code, Some(0), "{build:?}");
        for data in [b"\x00\xffab\nend".as_slice(), b"", b"ab\n\xff"] {
            let run = |name| {
                let mut p = Command::new(e.path(name)).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
                p.stdin.take().unwrap().write_all(data).unwrap();
                finish(p)
            };
            assert_eq!(run("bytes"), run("reference"));
        }
    }
}

#[test]
fn native_files() {
    let e = Env::new();
    e.write("files.rs", r#"use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write, BufWriter, Seek, SeekFrom};
use std::path::Path;
fn early() -> io::Result<()> {
    let mut b = BufWriter::new(File::create("early")?);
    b.write_all(b"before")?;
    File::open("missing")?;
    Ok(())
}
fn main() -> io::Result<()> {
    println!("{:?}",early());
    let mut writer = BufWriter::new(File::create("positions")?);
    writer.write_all(b"abc")?;
    writer.seek(SeekFrom::End(-2))?;
    writer.write_all(b"!")?;
    println!("{} {:?}", writer.stream_position()?, fs::read("positions")?);
    for i in 0..64 {
        let result = OpenOptions::new().read(i&1!=0).write(i&2!=0).append(i&4!=0)
            .create(i&8!=0).create_new(i&16!=0).truncate(i&32!=0).open("missing/sub");
        println!("{:?}", result.unwrap_err());
    }
    println!("{:?}", Path::new("early/child").try_exists());
    println!("{:?}", fs::copy(".", "ignored"));
    for _ in 0..512 { File::open("early")?; }

    let p = Path::new("sub").join("deep");
    fs::create_dir_all(&p)?;
    fs::create_dir_all(&p)?;
    let file = p.join("data.bin");
    fs::write(&file, b"")?;
    println!("{} {} {}",file.is_file(),p.is_dir(),file.metadata()?.len());
    let mut out = OpenOptions::new().append(true).open(&file)?;
    let too_long = out.set_len(u64::MAX).unwrap_err();
    println!("{too_long:?} {too_long}");
    let mut input = File::open(&file)?;
    let mut buf = [0u8; 4];
    println!("{}",input.read(&mut buf)?);
    out.write_all(&[0,255])?;
    println!("{} {buf:?}",input.read(&mut buf)?);
    println!("{:?}",fs::read_to_string(&file));
    out.write_all(&vec![42u8; 65539])?;
    println!("{} {}",input.metadata()?.len(),input.metadata()?.modified().is_ok());
    println!("{}",fs::copy(&file, "copy")?);
    fs::rename("copy","saved")?;
    println!("{:?}",fs::read("missing"));
    println!("{:?}",fs::read("sub"));
    let mut bad = "bad".to_string(); bad.push(0u8 as char); println!("{:?}",fs::read(bad));
    for item in fs::read_dir(&p)? {
        let ent = item?;
        println!("{:?} {:?} {}",ent.file_name(),ent.path(),ent.file_type()?.is_file());
    }
    fs::remove_file(&file)?;
    fs::remove_dir(&p)?;
    fs::create_dir_all("sub/a/b")?;
    fs::write("sub/a/b/drop", "gone")?;
    fs::remove_dir_all("sub")?;
    Ok(())
}"#);
    let rust = Command::new("rustc").current_dir(e.path(".")).args(["--edition=2024", "files.rs", "-o", "reference"]).output().unwrap();
    assert!(rust.status.success(), "{rust:?}");
    let run = |name: &str, dir: &str| {
        let cwd = e.path(dir);
        fs::create_dir(&cwd).unwrap();
        let out = Command::new(e.path(name)).current_dir(&cwd).output().unwrap();
        assert!(out.status.success(), "{:?} {}",out.status,String::from_utf8_lossy(&out.stderr));
        let mut files: Vec<_> = fs::read_dir(&cwd).unwrap().map(|f| {
            let f = f.unwrap();
            (f.file_name(),fs::read(f.path()).unwrap())
        }).collect();
        files.sort();
        (out.stdout,out.stderr,files)
    };
    let want = run("reference", "rust");
    for (dir, mode) in [("debug",""),("fast"," --release")] {
        let build = e.pon(&format!("build --no-daemon{mode} files.rs -o files"));
        assert_eq!(build.code, Some(0), "{build:?}");
        let got = run("files",dir);
        assert_eq!(String::from_utf8_lossy(&got.0),String::from_utf8_lossy(&want.0));
        assert_eq!(got.1,want.1);
        assert!(got.2 == want.2);
    }
}

#[test]
fn native_clocks() {
    let e = Env::new();
    e.write("clock.rs",r#"use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
fn main() {
    let t = Instant::now();
    let a = std::time::Instant::now();
    let delay = Duration::from_millis(1);
    std::thread::sleep(std::time::Duration::from_millis(1));
    assert!(t.elapsed().as_secs() <= 5);
    assert!(a.elapsed() >= delay);
    assert_eq!((a + delay) - a, delay);
    assert_eq!(a.checked_duration_since(a + delay), None);
    assert!(SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_secs() > 1600000000);
    assert!(std::fs::metadata("clock.rs").unwrap().modified().unwrap() > UNIX_EPOCH);
}"#);
    for mode in ["", " --release"] {
        let r = e.pon(&format!("run --no-daemon{mode} clock.rs"));
        assert_eq!(r.code,Some(0),"{r:?}");
    }
}

#[test]
fn io_contract_panics() {
    let e = Env::new();
    for (src, message) in [
        (r#"use std::io::Write; use std::fmt; struct BadFmt; impl fmt::Display for BadFmt { fn fmt(&self, _: &mut fmt::Formatter<'_>) -> fmt::Result { Err(fmt::Error) } } fn main() { let mut v: Vec<u8> = Vec::new(); let r = write!(&mut v, "a{}b", BadFmt); println!("res={:?} v={:?}", r, v); }"#, "a formatting trait implementation returned an error when the underlying stream did not"),
        (r#"use std::io::{self, Read}; struct BadRead; impl Read for BadRead { fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> { Ok(buf.len() + 1) } } fn main() { let mut b = [0u8; 4]; println!("{:?}", BadRead.read_exact(&mut b)); }"#, "range start index 5 out of range for slice of length 4"),
        (r#"use std::io::{self, Write}; struct BadWrite; impl Write for BadWrite { fn write(&mut self, buf: &[u8]) -> io::Result<usize> { Ok(buf.len() + 1) } fn flush(&mut self) -> io::Result<()> { Ok(()) } } fn main() { println!("{:?}", BadWrite.write_all(b"abcd")); }"#, "range start index 5 out of range for slice of length 4"),
        (r#"use std::io::{Write, Cursor}; fn main() { let mut c = Cursor::new(vec![1u8, 2]); c.set_position(u64::MAX); let r = c.write(b"a"); println!("{:?} pos={} len={}", r.err().map(|e| e.kind()), c.position(), c.get_ref().len()); }"#, "capacity overflow"),
    ] {
        e.write("io.rs", src);
        let r = e.pon("run --no-daemon io.rs");
        assert_eq!(r.code, Some(101), "{}", r.err);
        assert!(r.err.contains(message), "{}", r.err);
    }
}

#[test]
fn stdout_discards_failed_line() {
    let e = Env::new();
    e.write("io.rs", r#"use std::io::{self, Write}; fn main() {
        let mut out = io::stdout();
        assert_eq!(out.write_all(b"hello\n").unwrap_err().kind(), io::ErrorKind::BrokenPipe);
        out.flush().unwrap();
        out.write_all(b"no_nl").unwrap();
        assert!(out.flush().is_err());
        assert!(out.write_all(b"second\n").is_err());
        assert!(out.flush().is_err());
        assert!(out.write_all(b"tail").is_err());
    }"#);
    let r = e.pon("build --no-daemon io.rs -o io");
    assert_eq!(r.code, Some(0), "{}", r.err);
    let (reader, writer) = std::io::pipe().unwrap();
    drop(reader);
    assert!(Command::new(e.path("io")).stdout(writer).status().unwrap().success());
}

#[test]
fn native_commands_and_exit_codes() {
    let e = Env::new();
    for src in [
        r#"use std::process::{Command,Stdio,ExitCode};
use std::io::Write;
use std::env;
fn main()->ExitCode{
 println!("{}",Command::new("/bin/sh").args(["-c","kill -PIPE $$"]).status().unwrap());
 println!("{:?}",Command::new("/usr/bin/env").env_clear().env("Z","1").env("A","2").output().unwrap());
 println!("{:?}",Command::new("").status().unwrap_err().kind());
 println!("{:?}",env::var("CHECK_ME=x"));
 println!("{:#?} {:#?} {:>30?}",std::time::UNIX_EPOCH,std::process::ExitStatus::default(),ExitCode::from(3));
 println!("{:#?}",Command::new("echo").arg("hi").env("X","y").env_remove("PATH").current_dir(".").stdin(Stdio::null()).stdout(Stdio::inherit()).stderr(Stdio::piped()));
 let mut producer=Command::new("/bin/sh").envs([("VAR","done"),("A","abc")]).args(["-c","echo $VAR"]).stdout(Stdio::piped()).spawn().unwrap();
 let piped=Command::new("/bin/cat").stdin(producer.stdout.take().unwrap()).output().unwrap();
 println!("{:?} {:?}",piped,producer.wait());
 let dir=env::current_dir().unwrap();
 env::set_current_dir(&dir).unwrap();
 println!("{:?} {:?} {}",env::var("CHECK_ME"),env::var_os("CHECK_ME"),env::vars().any(|(k,v)|k=="CHECK_ME" && v=="123"));
 let out=Command::new("sh").args(["-c","printf '%s' \"$X\"; echo err >&2; exit 7"]).env_clear().env("X","a b").current_dir(&dir).output().unwrap();
 println!("{:?} {} {:?}",out,out.status,out.status.code());
 let mut c=Command::new("/bin/cat").stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
 c.stdin.take().unwrap().write_all(b"hello").unwrap();
 println!("{:?}",c.wait_with_output().unwrap());
 let x=Command::new("/bin/sh").args(["-c","dd if=/dev/zero bs=65536 count=5 >&2 2>/dev/null; printf ok"]).output().unwrap();
 println!("{:?} {}",x.stdout,x.stderr.len());
 println!("{:?}",Command::new("absent_pon_3412").status());

 let mut c=Command::new("echo");c.arg("one").arg("a b"); println!("{:?}",c);
 c.env("K","X").env("A","3").env_remove("X").current_dir(".");println!("{:?}",c);
 c.env_clear().env("K","X");println!("{:?}",c);
 println!("{:?}",Command::new("echo").env("PATH","/pon-missing").output());
 println!("{:?}",Command::new("sh").current_dir("/pon-no-333").output());

 let output = std::fs::File::create("log").unwrap();
 assert!(Command::new("/bin/echo").arg("saved").stdout(output).status().unwrap().success());
 assert_eq!(std::fs::read_to_string("log").unwrap(), "saved\n");
 ExitCode::from(7)
}
"#,
        r#"use std::process::ExitCode;
fn main()->Result<ExitCode,std::io::Error>{if std::env::var(String::from("CHECK_ME")).is_ok(){Ok(ExitCode::from(41))}else{std::fs::read("NO_PON_FILE_342")?;Ok(ExitCode::SUCCESS)}}
"#,
    ] {
        e.write("child.rs", src);
        let rust = Command::new("rustc").current_dir(e.path("."))
            .args(["--edition=2024", "child.rs", "-o", "reference"]).output().unwrap();
        assert!(rust.status.success(), "{rust:?}");
        for mode in ["", " --release"] {
            let build = e.pon(&format!("build --no-daemon{mode} child.rs -o child"));
            assert_eq!(build.code, Some(0), "{build:?}");
            for present in [false, true] {
                let run = |name| {
                    let mut cmd = Command::new(e.path(name));
                    cmd.current_dir(e.path(".")).env_remove("CHECK_ME");
                    if present { cmd.env("CHECK_ME", "123"); }
                    cmd.output().unwrap()
                };
                assert_eq!(run("child"), run("reference"));
            }
        }
    }
}

#[test]
fn removal_stays_in_the_open_directory() {
    let e = Env::new();
    e.write("remove.rs", r#"use std::{fs,path::Path};
fn main() {
    fs::remove_dir_all("tree").unwrap();
    assert!(Path::new("../outside/keep").exists());
    fs::remove_dir_all("link").unwrap();
    assert!(Path::new("../outside/keep").exists());
    for path in ["a/.", "a/./", "a/inner/..", "."] {
        fs::create_dir_all("a/inner").unwrap();
        fs::write("a/keep", "abc").unwrap();
        let entry = fs::read_dir("a").unwrap().next().unwrap().unwrap();
        println!("{:?} {} {} {:?}", fs::remove_dir_all(path), Path::new("a").exists(),
                 Path::new("a/keep").exists(), entry.file_type().map(|t| t.is_file() || t.is_dir()));
    }
}"#);
    fs::create_dir(e.path("outside")).unwrap();
    e.write("outside/keep", "keep");
    let run = |name: &str| {
        let cwd = e.path(&format!("{name}-tmp"));
        fs::create_dir_all(cwd.join("tree/sub")).unwrap();
        std::os::unix::fs::symlink(e.path("outside"), cwd.join("tree/sub/link")).unwrap();
        std::os::unix::fs::symlink(e.path("outside"), cwd.join("link")).unwrap();
        let out = Command::new(e.path(name)).current_dir(&cwd).output().unwrap();
        assert!(out.status.success() && cwd.is_dir(), "{out:?}");
        out.stdout
    };
    assert!(Command::new("rustc").current_dir(e.path("."))
        .args(["--edition=2024", "remove.rs", "-o", "reference"]).status().unwrap().success());
    let want = run("reference");
    for (name, mode) in [("debug", ""), ("fast", " --release")] {
        let r = e.pon(&format!("build --no-daemon{mode} remove.rs -o {name}"));
        assert_eq!(r.code, Some(0), "{r:?}");
        assert_eq!(run(name), want);
    }
}

#[test]
fn build_target_flag() {
    let e = Env::new();
    e.write("hi.pon", HELLO);
    let host = pon_ir::Platform::host().triple();
    let r = e.pon(&format!("build hi.pon --target {host} -o hi_host"));
    assert_eq!(r.code, Some(0), "{r:?}");
    let out = Command::new(e.path("hi_host")).output().unwrap();
    assert_eq!((out.status.code(), &out.stdout[..]), (Some(0), b"hello\n".as_slice()));
    let cross = if host == "aarch64-apple-darwin" { "aarch64-unknown-linux-gnu" } else { "aarch64-apple-darwin" };
    let cr = e.pon(&format!("build hi.pon --target {cross} -o hi_cross"));
    assert_eq!(cr.code, Some(0), "{cr:?}");
    let bytes = fs::read(e.path("hi_cross")).unwrap();
    if cross.contains("linux") { assert_eq!(&bytes[..4], b"\x7fELF"); } else { assert_eq!(&bytes[..4], &0xfeed_facfu32.to_le_bytes()); }
    let win = e.pon("build hi.pon --target x86_64-pc-windows-msvc -o hi_win");
    assert_eq!(win.code, Some(0), "{win:?}");
    assert_eq!(&fs::read(e.path("hi_win")).unwrap()[..2], b"MZ");
    let bad = e.pon("build hi.pon --target wasm32-wasip1 -o hi_wasm");
    assert!(bad.code == Some(2) && bad.err.contains("32-bit"), "{bad:?}");
    let intel = e.pon("build hi.pon --target x86_64-apple-darwin -o hi_intel_mac");
    assert_eq!(intel.code, Some(0), "{intel:?}");
    // A Mach-O file for x86-64.
    assert_eq!(&fs::read(e.path("hi_intel_mac")).unwrap()[..8], &[0xcf, 0xfa, 0xed, 0xfe, 7, 0, 0, 1]);
}

#[test]
fn intel_mach_o() {
    let e = Env::new();
    e.write("intel.rs", r#"use std::fs;
fn main() {
    let mut buf = [1u8; 32768];
    buf[32767] = 7;
    fs::write("bytes", &buf).unwrap();
    let file = fs::File::open("bytes").unwrap();
    println!("{} {} {} {}", std::env::consts::ARCH, file.metadata().unwrap().len(),
        fs::metadata("bytes").unwrap().len(), fs::read("bytes").unwrap()[32767]);
}
"#);
    let runnable = cfg!(target_os = "macos") && (cfg!(target_arch = "x86_64") ||
        Command::new("/usr/bin/arch").args(["-x86_64", "/usr/bin/true"]).output().is_ok_and(|r| r.status.success()));
    for (flag, name) in [("", "debug"), ("--release ", "release")] {
        let r = e.pon(&format!("build {flag}intel.rs --target x86_64-apple-darwin -o {name}"));
        assert_eq!(r.code, Some(0), "{r:?}");
        let bytes = fs::read(e.path(name)).unwrap();
        assert_eq!(&bytes[..12], &[0xcf, 0xfa, 0xed, 0xfe, 7, 0, 0, 1, 3, 0, 0, 0]);
        for sym in ["_stat$INODE64", "_fstat$INODE64"] {
            assert!(bytes.windows(sym.len()).any(|w| w == sym.as_bytes()), "{name}: missing {sym}");
        }
        if runnable {
            let out = Command::new(e.path(name)).current_dir(e.path(".")).output().unwrap();
            assert!(out.status.success(), "{out:?}");
            assert_eq!(out.stdout, b"x86_64 32768 32768 7\n");
        }
    }
}

#[test]
fn run_inherits_client_group_and_mask() {
    use std::os::unix::{fs::PermissionsExt, process::CommandExt};
    unsafe extern "C" { fn umask(mask: u16) -> u16; fn getpgrp() -> i32; }
    let e = Env::new();
    e.write("file.rs", r#"fn main(){std::fs::write("mask-test", "ok").unwrap();}"#);
    e.write("group.rs", r#"use std::sync::atomic::{AtomicU32, Ordering};
static N: AtomicU32 = AtomicU32::new(7);
static SHELL: &str = "/bin/sh";
fn main(){
    assert_eq!(N.fetch_add(1, Ordering::SeqCst), 7);
        let status = std::process::Command::new(SHELL).args(["-c","ps -o pgid= -p $$"]).status().unwrap();
        assert!(status.success());
        println!("{:?}", std::env::args().collect::<Vec<_>>());
    }"#);
    assert_eq!(e.pon("check file.rs").code, Some(0));
    let mut cmd = e.cmd("run file.rs");
    // SAFETY: only an async-signal-safe system call in the forked child.
    unsafe { cmd.pre_exec(|| { umask(0o027); Ok(()) }); }
    assert!(cmd.status().unwrap().success());
    assert_eq!(fs::metadata(e.path("mask-test")).unwrap().permissions().mode() & 0o777, 0o640);
    for mode in ["", " --release"] {
        let out = e.cmd(&format!("run{mode} group.rs --")).args(["", "a b"]).output().unwrap();
        assert!(out.status.success(), "{out:?}");
        // SAFETY: getpgrp has no preconditions.
        let group = unsafe { getpgrp() };
        assert_eq!(String::from_utf8(out.stdout).unwrap().trim(), format!("{group}\n[\"group.rs\", \"\", \"a b\"]"));
    }
    e.daemon();
}

#[test]
fn daemon_runs_observe_client_limits() {
    use std::os::unix::process::CommandExt;
    unsafe extern "C" { fn setrlimit(resource: i32, pair: *const [u64; 2]) -> i32; }
    let e = Env::new();
    e.write("limit.rs", r#"fn main(){
        let mut open = Vec::new();
        for _ in 0..220 {
            if let Ok(f) = std::fs::File::open("/dev/null") { open.push(f); } else { break; }
        }
        println!("{}", open.len());
    }"#);
    let limited = |args: &str, max| {
        let mut cmd = e.cmd(args);
        // SAFETY: RLIMIT_NOFILE takes two u64 values (7 on Linux, 8 on Darwin).
        // The child has its own limits and no pointer escapes the pre-exec callback.
        unsafe { cmd.pre_exec(move || {
            const RLIMIT_NOFILE: i32 = if cfg!(target_os = "linux") { 7 } else { 8 };
            if setrlimit(RLIMIT_NOFILE, &[max, max]) != 0 { return Err(std::io::Error::last_os_error()); }
            Ok(())
        }); }
        let output = cmd.output().unwrap();
        assert!(output.status.success(), "{output:?}");
        String::from_utf8(output.stdout).unwrap()
    };
    limited("check limit.rs", 128);
    let direct = |n| limited("run --no-daemon limit.rs", n);
    assert_ne!(direct(32), direct(128));
    assert_eq!(limited("run limit.rs", 32), direct(32));
    // This hard limit exceeds the daemon's. Only the client can supply it.
    assert_eq!(limited("run limit.rs", 256), direct(256));
    assert_eq!(limited("run limit.rs", 128), direct(128));
    e.daemon();
}

#[test]
fn closed_stdout_is_not_reused_by_files() {
    use std::os::unix::process::CommandExt;
    unsafe extern "C" { fn close(fd: i32) -> i32; }
    let e = Env::new();
    e.write("closed.rs", r#"use std::io::Write;
fn main() {
    let mut f = std::fs::File::create("data").unwrap();
    println!("should not enter the file");
    f.write_all(b"saved").unwrap();
}"#);
    for mode in ["", " --release"] {
        let built = e.pon(&format!("build{mode} --no-daemon closed.rs -o closed"));
        assert_eq!(built.code, Some(0), "{built:?}");
        let mut cmd = Command::new(e.path("closed"));
        cmd.current_dir(e.path("."));
        // SAFETY: close is async-signal-safe and only affects the child.
        unsafe { cmd.pre_exec(|| { close(1); Ok(()) }); }
        assert!(cmd.status().unwrap().success());
        assert_eq!(fs::read(e.path("data")).unwrap(), b"saved");
    }
}

#[test]
fn edits_to_supertraits_invalidate_object_bounds() {
    let e = Env::new();
    for command in ["check a.pon --json", "build a.pon -o x --json", "build --release a.pon -o x --json"] {
        for (bound, code) in [(": Send", 0), ("", 1), (": Send", 0)] {
            e.write("a.pon", &format!("trait A{bound} {{}}
                trait B: A {{}}
                trait C: B {{}}
                fn send<T: Send>(_: T) {{}}
                fn f(x: Box<dyn C>) {{ send(x) }}
                fn g(x: Box<dyn C>) -> Box<dyn C + Send> {{ x }}
                fn main() {{}}"));
            let warm = e.pon(command);
            assert_eq!(warm.code, Some(code), "{warm:?}");
            assert_eq!(warm, e.pon(&format!("{command} --no-daemon")));
        }
    }
}

#[test]
fn stdin_read_ahead_before_child() {
    let e = Env::new();
    e.write("read.rs", r#"use std::process::{Command, Stdio};
fn main() {
    let mut line = String::new();
    std::io::stdin().read_line(&mut line).unwrap();
    let out = Command::new("/bin/cat").stdin(Stdio::inherit()).output().unwrap();
    println!("{}", out.stdout.len());
}"#);
    e.write("lines", &"x\n".repeat(5000));
    for mode in ["", " --no-daemon", " --release"] {
        let out = e.cmd(&format!("run{mode} read.rs")).stdin(fs::File::open(e.path("lines")).unwrap()).output().unwrap();
        assert!(out.status.success(), "{out:?}");
        assert_eq!(out.stdout, b"1808\n");
    }
}

#[test]
fn opaque_result_changes_capture() {
    let e = Env::new();
    for (value, code) in [("Box::new(2)", 0), ("std::rc::Rc::new(2)", 1), ("Box::new(2)", 0)] {
        e.write("a.pon", &format!("fn send<T: Send>(_: T) {{}}
            fn get() -> impl Fn() -> i32 {{ let n = {value}; move || *n }}
            fn main() {{ send(get()); }}"));
        let warm = e.pon("check a.pon --json");
        assert_eq!(warm.code, Some(code), "{warm:?}");
        assert_eq!(warm, e.pon("check a.pon --json --no-daemon"));
    }
}

#[path = "../../pon_front/tests/common/mixed.rs"]
#[allow(dead_code)]
mod mixed;

#[test]
fn mixed_pipelines_in_both_modes() {
    let e = Env::new();
    let mut r = kept::Rng(std::env::var("PON_FUZZ_SEED").ok().and_then(|s| s.parse().ok()).unwrap_or(1));
    let mut src = mixed::ITEMS.to_owned();
    let mut calls = String::new();
    for n in 0..19 {
        src += &format!("fn test{n}() {{ {} }}\n", mixed::body(&mut r));
        calls += &format!("test{n}(); ");
    }
    src += &format!("fn main() {{ {calls} }}\n");
    e.write("mixed.rs", &src);
    e.write("mixed.pon", &src);
    for (flag, mode) in [("-Copt-level=0", ""), ("-O", "--release")] {
        let made = Command::new("rustc").args(["--edition", "2024", flag, "-Awarnings", "-o"]).arg(e.path("mixed")).arg(e.path("mixed.rs")).output().unwrap();
        assert!(made.status.success(), "{}", String::from_utf8_lossy(&made.stderr));
        let theirs = Command::new(e.path("mixed")).output().unwrap();
        assert!(theirs.status.success());
        let ours = e.pon(format!("run mixed.pon {mode}").trim_end());
        assert_eq!(ours.code, Some(0), "{}", ours.err);
        assert_eq!(ours.out.as_bytes(), theirs.stdout, "{src}");
    }
}

#[test]
fn native_argument_bytes_and_environment_paths() {
    use std::os::unix::ffi::OsStrExt;
    let e = Env::new();
    e.write("os.rs", r#"fn main(){
        let mut args = std::env::args_os();
        assert_eq!(args.len(), 2);
        assert_eq!(args.next_back().unwrap().as_encoded_bytes(), &[255, 99]);
        assert!(std::env::current_exe().unwrap().is_absolute());
        println!("{:?}", std::env::temp_dir());
    }"#);
    for mode in ["", " --release", " --no-daemon"] {
        let out = e.cmd(&format!("run{mode} os.rs --")).arg(std::ffi::OsStr::from_bytes(&[255,99]))
            .env("TMPDIR", "a b").output().unwrap();
        assert!(out.status.success(), "{out:?}");
        assert_eq!(out.stdout, b"\"a b\"\n");
    }
}

/// Which panics must name the line with `at N`, in generic functions, methods of traits and closures.
const PLACES: &str = r#"use std::fmt::{self, Display};
struct W<T> { v: Vec<T> }
impl<T: Clone> W<T> {
    fn at(&self, i: usize) -> T {

        self.v[i].clone() // at 0
    }
    #[inline(always)]
    fn small(&self, i: usize) -> &T { &self.v[i] } // at 1
}
trait Area {
    fn area(&self) -> i32;
    fn part(&self, by: i32) -> i32 {
        self.area() / by // at 2
    }
}
struct Sq(i32);
impl Area for Sq { fn area(&self) -> i32 { self.0 * self.0 } }
fn pick<T: Copy>(
    v: &[T],
    i: usize,
) -> T {
    let f = |i: usize| {
        v[i] // at 3
    };
    f(i)
}
impl<T: Display> Display for W<T> {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        if self.v.len() == 1 {
            panic!("only one"); // at 4
        }
        write!(f, "{}", self.v[0])
    }
}
fn plain(k: i32) -> i32 {
    let g = |z: i32| {
        100 / (z - k) // at 5
    };
    g(k)
}
fn main() {
    let which = 0;
    let w = W { v: vec![1, 2] };
    match which {
        0 => { w.at(7); }
        1 => { w.small(8); }
        2 => { println!("{}", Sq(3).part(w.v.len() as i32 - 2)); }
        3 => { pick(&["a"], 9); }
        4 => { println!("{}", W { v: vec!['c'] }); }
        5 => { plain(4); }
        _ => { let v: Vec<i32> = (0..3).map(|i| {
            10 / (i - 1) // at 6
        }).collect(); println!("{v:?}"); }
    }
}
"#;

#[test]
fn panics_name_the_line_in_the_file() {
    let e = Env::new();
    for n in 0..7 {
        for before in ["", "\n\n// moved down\n"] {
            let text = format!("{before}{}", PLACES.replace("which = 0", &format!("which = {n}")));
            e.write("places.pon", &text);
            let line = 1 + text.lines().position(|l| l.ends_with(&format!("// at {n}"))).unwrap();
            for args in ["run places.pon", "run places.pon --release", "run places.pon --no-daemon", "run places.pon --release --no-daemon"] {
                let r = e.pon(args);
                assert_eq!(r.code, Some(101), "{n} {args}: {r:?}");
                assert!(r.err.contains(&format!("panicked at places.pon:{line}:")), "{n} {args}, line {line}: {}", r.err);
            }
        }
    }
}

#[test]
fn edits_toggle_panic_cleanup() {
    let e = Env::new();
    for flags in ["", " --release"] {
        for destructor in ["", "impl Drop for G { fn drop(&mut self) { println!(\"drop\"); } }", ""] {
            e.write("a.pon", &format!(r#"
struct G;
fn inner() {{ let a = String::from("memory"); println!("{{}}", a); panic!("bad"); }}
fn main() {{ let _g = G; inner(); }}
{destructor}
"#));
            let args = format!("run a.pon{flags}");
            let cached = e.pon(&args);
            assert_eq!(cached, e.pon(&format!("{args} --no-daemon")));
            assert_eq!(cached.code, Some(101), "{cached:?}");
            assert_eq!(cached.out, if destructor.is_empty() { "memory\n" } else { "memory\ndrop\n" });
            assert_eq!(e.pon("check a.pon").code, Some(0));
            assert_eq!(cached, e.pon(&args));
        }
    }
}

/// Every closure and function value has a type of its own, however many there are.
#[test]
fn thousands_of_function_values() {
    let e = Env::new();
    let list = "f, |x| x + 1, ".repeat(1100);
    e.write("many.pon", &format!("fn f(x: u64) -> u64 {{ x * 2 }}\nfn main() {{\n    let v: Vec<fn(u64) -> u64> = vec![{list}];\n    println!(\"{{}} {{}}\", v.len(), v.iter().fold(0, |a, f| f(a) % 1000));\n    println!(\"{{:?}}\", std::fs::read_to_string(\"nothing here\").is_err());\n}}\n"));
    for args in ["run many.pon --no-daemon", "run many.pon --release --no-daemon"] {
        let r = e.pon(args);
        assert_eq!((r.code, r.out.as_str()), (Some(0), "2200 375\ntrue\n"), "{args}: {}", r.err);
    }
}

/// One function may have to do with any number of types: each closure is one, and what is made with it.
#[test]
fn thousands_of_types_in_one_function() {
    let mut text = String::from("trait T { fn go(&self) -> i64; }\n");
    for i in 0..800 { text += &format!("struct S{i}; impl T for S{i} {{ fn go(&self) -> i64 {{ {i} }} }}\n") }
    text += "fn main() {\n let v: Vec<i64> = vec![1, 2]; let mut s = 0i64;\n";
    for i in 0..800 { text += &format!(" s += v.iter().map(|x| x + {i}).sum::<i64>();\n") }
    text += " let all: Vec<Box<dyn T>> = vec![";
    for i in 0..800 { text += &format!("Box::new(S{i}), ") }
    text += "];\n println!(\"{s} {}\", all.iter().map(|t| t.go()).sum::<i64>());\n}\n";
    let e = Env::new();
    e.write("types.pon", &text);
    let r = e.pon("run types.pon --no-daemon");
    assert_eq!((r.code, r.out.as_str()), (Some(0), "641600 319600\n"), "{}", r.err);
}

#[test]
fn library_panic_call_sites() {
    let e = Env::new();
    let source = r#"use std::cell::RefCell;
use std::collections::HashMap;
fn fail(i: usize) {
    let c = RefCell::new(0);
    let _guard = c.borrow_mut();
    let m: HashMap<i32, i32> = HashMap::new();
    match i {
        0 => {	let _ = "界"; c.borrow_mut(); }
        1 => {	let _ = "界"; let _ = m /* [ */ [&4]; }
        2 => {	let _ = "界"; let _ = [1].chunks(0); }
        3 => {	let _ = "界"; let _ = [1,2].split_at(4); }
        4 => {	let _ = "界"; [1,2].copy_within(1..8,0); }
        5 => {	let _ = "界"; c.replace_with(|_| 3); }
        _ => {	let _ = "界"; [1,2].rotate_left(7); }
    }
}
fn main() { fail(std::env::args().nth(1).unwrap().parse().unwrap()); }
"#;
    for prefix in ["", "\n\n"] {
        e.write("sites.rs", &format!("{prefix}{source}"));
        let build = Command::new("rustc").current_dir(e.path("."))
            .args(["--edition=2024", "-Awarnings", "sites.rs", "-o", "reference"]).output().unwrap();
        assert!(build.status.success(), "{build:?}");
        for i in 0..7 {
            let reference = Command::new(e.path("reference")).arg(i.to_string()).output().unwrap();
            assert_eq!(reference.status.code(), Some(101));
            let err = String::from_utf8(reference.stderr).unwrap();
            let at = err.split_once("panicked at ").unwrap().1.lines().next().unwrap();
            for mode in ["", " --release", " --no-daemon", " --release --no-daemon"] {
                let got = e.pon(&format!("run sites.rs{mode} -- {i}"));
                assert_eq!(got.code, Some(101), "{i} {mode} {got:?}");
                let expected = if i == 6 { "library/" } else { at };
                assert!(got.err.contains(&format!("panicked at {expected}")), "{i} {mode} {at} {got:?}");
            }
        }
    }
}

#[test]
fn panic_places_match_rustc() {
    let e = Env::new();
    let source = r#"use std::cell::RefCell;
use std::collections::HashMap;
use std::ops::{Index, IndexMut};
use std::time::Duration;

#[derive(Clone)]
struct Node {
    a: RefCell<i32>,
}

#[derive(Clone)]
struct GenNode<T> {
    a: RefCell<T>,
}

struct Grid(Vec<i32>, usize);
fn grid_helper() -> i32 {
    panic!("from helper")
}
impl Index<(usize, usize)> for Grid {
    type Output = i32;
    fn index(&self, p: (usize, usize)) -> &i32 {
        let f = || -> usize { panic!("cl in index") };
        if p.0 == 99 { let _ = grid_helper(); }
        if p.0 == 98 { let _ = f(); }
        if p.0 == 97 { let o: Option<i32> = None; let _ = o.unwrap(); }
        &self.0[p.0 * self.1 + p.1]
    }
}
impl IndexMut<(usize, usize)> for Grid {
    fn index_mut(&mut self, p: (usize, usize)) -> &mut i32 {
        &mut self.0[p.0 * self.1 + p.1]
    }
}

fn generic_cases<T>(v: &[T], k: usize, zero: i32, max_i: i32) {
    let a = 1;
    let b = 9;
    let arr = [10, 20];
    let c = RefCell::new(4);
    let _g = c.borrow_mut();
    let m: HashMap<i32, i32> = HashMap::new();
    let none: Option<i32> = None;
    let err: Result<i32, &str> = Err("nope");
    let cl = || {
        match k {
            0 => { let _ = c.borrow(); }
            1 => { let _ = m[&8]; }
            2 => { let _ = v.chunks(0); }
            3 => { let _ = &v[(a..b)]; }
            4 => { let r = a..b; let _ = &v[r]; }
            5 => { let _ = none.unwrap(); }
            6 => { let _ = err.expect("bad"); }
            7 => { let _ = max_i + 1; }
            8 => { let _ = 10 / zero; }
            9 => { let _ = arr[b]; }
            _ => {}
        }
    };
    if k <= 9 { cl(); return; }
    match k {
        10 => { let _ = c.borrow_mut(); }
        11 => { let _ = m[&8]; }
        12 => { let _ = v.chunks(0); }
        13 => { let _ = &v[a..b]; }
        14 => { let _ = none.expect("gen"); }
        15 => { let _ = max_i + 1; }
        16 => { let _ = 10 / zero; }
        17 => { let _ = arr[b]; }
        _ => {}
    }
}

fn gclamp<T: Ord>(x: T, a: T, b: T) -> T { x.clamp(a, b) }
fn run_fn<F: Fn(&Grid, (usize, usize)) -> &i32>(f: F, g: &Grid) -> i32 { *f(g, (9, 0)) }
#[derive(Clone)] struct OptCell { r: Option<RefCell<i32>> }
#[derive(Clone)] struct VecCell { r: Vec<RefCell<i32>> }
#[derive(Clone)] struct TupCell { r: (RefCell<i32>,) }
#[derive(Clone)] struct ArrCell { r: [RefCell<i32>; 1] }

fn main() {
    let k: usize = std::env::args().nth(1).unwrap().parse().unwrap();
    let zero = (std::env::args().count() as i32) - 2;
    let max_i = i32::MAX - zero;
    let v = vec![1, 2];
    if k <= 17 {
        generic_cases(&v, k, zero, max_i);
        return;
    }
    let mut grid = Grid(vec![1, 2, 3, 4], 2);
    match k {
        18 => { let _ = grid[(9, 0)]; }
        19 => { grid[(9, 0)] = 5; }
        20 => { let _ = grid[(97, 0)]; }
        21 => { let _ = grid[(98, 0)]; }
        22 => { let _ = grid[(99, 0)]; }
        23 => { let _ = Grid::index(&grid, (9, 0)); }
        24 => { let mut u = vec![1, 2]; u.reserve(usize::MAX); }
        25 => { let c = RefCell::new(1); let _g = c.borrow_mut(); let _d = c.clone(); }
        26 => { let n = Node { a: RefCell::new(1) }; let _g = n.a.borrow_mut(); let _m = n.clone(); }
        27 => { let n = GenNode { a: RefCell::new(1i32) }; let _g = n.a.borrow_mut(); let _m = n.clone(); }
        28 => { let mut d = Duration::from_secs(1); d /= zero as u32; println!("{d:?}"); }
        29 => { let mut u = vec![1]; let _ = Vec::remove(&mut u, 3); }
        30 => { let mut u = vec![1]; let _ = u.swap_remove(5); }
        31 => { let _ = 'a'.to_digit(37); }
        32 => { let _ = (2i32 + zero).pow(31); }
        33 => { let _ = (i32::MIN + zero).abs(); }
        34 => { let _ = (usize::MAX - zero as usize).next_power_of_two(); }
        35 => { let _ = (usize::MAX - zero as usize).next_multiple_of(2); }
        36 => { let _ = String::from("b").clamp(String::from("c"), String::from("a")); }
        37 => { let _ = 5i32.clamp(10, 2); }
        38 => { let _ = gclamp(5i32, 10, 2); }
        39 => { let _ = i32::from_str_radix("10", 37); }
        40 => { let mut s = String::from("hé"); let _ = s.split_off(2); }
        41 => { let mut s = String::from("hé"); let _ = s.drain(1..2); }
        42 => { let mut s = String::from("hé"); let _ = s.drain(2..3); }
        43 => { let _ = 'x'.clamp('z', 'b'); }
        44 => { let _ = std::cmp::Ord::clamp('x', 'z', 'b'); }
        45 => { let _ = gclamp('x', 'z', 'b'); }
        46 => { let f: fn(Option<i32>) -> i32 = Option::unwrap; let _ = f(None); }
        47 => { let _ = vec![None::<i32>].into_iter().map(Option::unwrap).next(); }
        48 => { let a = OptCell { r: Some(RefCell::new(1)) }; let _g = a.r.as_ref().unwrap().borrow_mut(); let _ = a.clone(); }
        49 => { let a = VecCell { r: vec![RefCell::new(1)] }; let _g = a.r[0].borrow_mut(); let _ = a.clone(); }
        50 => { let a = TupCell { r: (RefCell::new(1),) }; let _g = a.r.0.borrow_mut(); let _ = a.clone(); }
        51 => { let a = ArrCell { r: [RefCell::new(1)] }; let _g = a.r[0].borrow_mut(); let _ = a.clone(); }
        52 => { let f = <Grid as Index<(usize, usize)>>::index; let _ = f(&grid, (9, 0)); }
        53 => { let f = Option::unwrap; let _ = f(None::<i32>); }
        54 => { let _ = run_fn(<Grid as Index<(usize, usize)>>::index, &grid); }
        55 => { let _ = "界"; let _ = plus(i32::MAX); }
        56 => { let _ = passes(&[1, 2],
            2); }
        57 => { let _ = passes::<u8>(&[], 0); }
        58 => { let k = Kept { v: vec![1] }; let _ = k.at(0) + k
            .at(1); }
        59 => { let _ = Kept::of(k as u32 - 59); }
        60 => { let _ = down(3); }
        61 => { let _ = inside(2); }
        62 => { let _: Vec<i32> = [1, i32::MAX].iter().map(|x| plus(*x)).collect(); }
        _ => {}
    }
}
#[track_caller] fn plus(x: i32) -> i32 { x + 1 }
#[track_caller] fn passes<T: Copy>(v: &[T], i: usize) -> T {
    let last = *v.last().unwrap();
    if i == 9 { last } else { v[i] }
}
struct Kept { v: Vec<i32> }
impl Kept {
    #[track_caller] fn at(&self, i: usize) -> i32 { passes(&self.v, i) }
    #[track_caller] const fn of(n: u32) -> u32 { if n == 0 { panic!("none") } 7 / n }
}
#[track_caller] fn down(n: u32) -> u32 { if n == 0 { unreachable!("end {}", n) } down(n - 1) + 1 }
#[track_caller] fn inside(n: i32) -> i32 { let f = |x: i32| {
    assert_eq!(x, n); x };
    f(1) }
"#;
    let parse = |stderr: &str| -> (String, String) {
        let rest = stderr.split_once("panicked at ").expect(stderr).1;
        let mut lines = rest.lines();
        let loc = lines.next().unwrap();
        let msg = lines.next().unwrap_or("").to_string();
        let norm = if loc.starts_with("library/") || loc.contains("/rustc/") {
            "library/".to_string()
        } else {
            loc.to_string()
        };
        (norm, msg)
    };
    e.write("places.rs", source);
    for (release, rflags, pflags, rbin, pbin) in [
        (false, vec!["--edition=2024", "-Awarnings", "places.rs", "-o", "ref_d"], "build --no-daemon places.rs -o pon_d", "ref_d", "pon_d"),
        (true, vec!["--edition=2024", "-O", "-Awarnings", "places.rs", "-o", "ref_r"], "build --no-daemon --release places.rs -o pon_r", "ref_r", "pon_r"),
    ] {
        let build = Command::new("rustc").current_dir(e.path(".")).args(&rflags).output().unwrap();
        assert!(build.status.success(), "{build:?}");
        let pb = e.pon(pflags);
        assert_eq!(pb.code, Some(0), "{pb:?}");
        for k in 0..63 {
            let ro = Command::new(e.path(rbin)).arg(k.to_string()).output().unwrap();
            let po = Command::new(e.path(pbin)).arg(k.to_string()).output().unwrap();
            assert_eq!(po.status.code(), ro.status.code(), "k={k} release={release}");
            if ro.status.code() == Some(101) {
                let rp = parse(&String::from_utf8(ro.stderr).unwrap());
                let pp = parse(&String::from_utf8(po.stderr).unwrap());
                assert_eq!(pp, rp, "k={k} release={release}");
            }
        }
    }
}

#[test]
fn run_preserves_tty_extra_fds_and_abort_drops_unflushed_line() {
    let e = Env::new();
    // yc03: std::process::abort() must not flush an unfinished print! line.
    e.write("yc03.rs", "fn main() {\n    println!(\"line\");\n    print!(\"lost?\");\n    std::process::abort();\n}\n");
    for args in ["run yc03.rs --no-daemon", "run yc03.rs --release --no-daemon", "run yc03.rs", "run yc03.rs --release"] {
        let r = e.pon(args);
        assert_eq!(r.code, Some(134), "{args}: {r:?}");
        assert_eq!(r.out, "line\n", "{args}: {r:?}");
    }
    for (args, bin) in [("build --no-daemon yc03.rs -o p_d", "p_d"), ("build --no-daemon --release yc03.rs -o p_r", "p_r")] {
        let b = e.pon(args);
        assert_eq!(b.code, Some(0), "{args}: {b:?}");
        let out = Command::new(e.path(bin)).output().unwrap();
        assert_eq!(out.stdout, b"line\n", "{args}: {out:?}");
        assert_eq!(std::os::unix::process::ExitStatusExt::signal(&out.status), Some(6), "{args}: {out:?}");
    }

    // yc02: pon run keeps caller-inherited descriptors > 2 (such as shell <(..) and 5<file).
    e.write("yc02.rs", "fn main() {\n    for a in std::env::args().skip(1) {\n        println!(\"{:?}\", std::fs::read_to_string(&a).map_err(|e| e.to_string()));\n    }\n}\n");
    for flag in ["--no-daemon", ""] {
        let cmd = format!("\"{}\" run {flag} yc02.rs -- <(echo sub)", e.exe.display());
        let out = Command::new("bash").args(["-c", &cmd]).current_dir(e.path("."))
            .env("PON_SOCKET_DIR", &e.sockets).env("PON_IDLE_MS", e.idle_ms.to_string()).output().unwrap();
        assert!(out.status.success(), "{flag}: {out:?}");
        assert_eq!(String::from_utf8_lossy(&out.stdout), "Ok(\"sub\\n\")\n", "{flag}: {out:?}");
    }
    // 5<file passed through to a child process under pon run.
    e.write("five.txt", "from5\n");
    e.write("fd5.rs", "use std::process::Command;\nfn main() {\n    let o = Command::new(\"sh\").args([\"-c\", \"cat <&5\"]).output().unwrap();\n    print!(\"{}\", String::from_utf8(o.stdout).unwrap());\n}\n");
    for flag in ["--no-daemon", ""] {
        let cmd = format!("\"{}\" run {flag} fd5.rs 5<five.txt", e.exe.display());
        let out = Command::new("bash").args(["-c", &cmd]).current_dir(e.path("."))
            .env("PON_SOCKET_DIR", &e.sockets).env("PON_IDLE_MS", e.idle_ms.to_string()).output().unwrap();
        assert!(out.status.success(), "5<: {flag}: {out:?}");
        assert_eq!(String::from_utf8_lossy(&out.stdout), "from5\n", "5<: {flag}: {out:?}");
    }

    // yc01: under the daemon, pon run opens /dev/tty when run in a terminal session.
    e.write("yc01.rs", "fn main() {\n    println!(\"{:?}\", std::fs::File::open(\"/dev/tty\").map(|_| ()).map_err(|e| e.to_string()));\n}\n");
    let py = r#"import fcntl, os, pty, subprocess, sys, termios
m, s = pty.openpty()
def setup():
    os.setsid()
    fcntl.ioctl(s, termios.TIOCSCTTY, 0)
env = dict(os.environ, PON_SOCKET_DIR=sys.argv[2], PON_IDLE_MS='60000')
p = subprocess.Popen([sys.argv[1], 'run', 'yc01.rs'], stdin=s, stdout=subprocess.PIPE, stderr=subprocess.PIPE, preexec_fn=setup, env=env)
os.close(s)
out, err = p.communicate(timeout=15)
os.close(m)
sys.stdout.buffer.write(out)
sys.stderr.buffer.write(err)
sys.exit(p.returncode)
"#;
    let out = Command::new("python3").args(["-c", py, &e.exe.display().to_string(), &e.sockets.display().to_string()])
        .current_dir(e.path(".")).output().unwrap();
    assert!(out.status.success(), "yc01: {out:?}");
    assert_eq!(String::from_utf8_lossy(&out.stdout), "Ok(())\n", "yc01: {out:?}");
}

#[test]
fn file_try_clone_shares_offset() {
    let e = Env::new();
    e.write("clone.rs", r#"use std::fs::{File, OpenOptions};
use std::io::{Read, Seek, SeekFrom, Write};
fn main() {
    let mut f = OpenOptions::new().read(true).write(true).create(true).truncate(true).open("f.txt").unwrap();
    f.write_all(b"abcdef").unwrap();
    let mut g = f.try_clone().unwrap();
    f.seek(SeekFrom::Start(2)).unwrap();
    drop(f);
    let mut s = String::new();
    g.read_to_string(&mut s).unwrap();
    println!("{s}");
}
"#);
    for args in ["run --no-daemon clone.rs", "run --no-daemon --release clone.rs"] {
        let r = e.pon(args);
        assert_eq!(r.code, Some(0), "{args}: {r:?}");
        assert_eq!(r.out, "cdef\n", "{args}: {r:?}");
    }
}

/// Types with parameters that are left out, `impl` blocks for some of them, and associated types with lifetimes, each in
/// another file than what uses it.
#[test]
fn types_of_several_files() {
    let e = Env::new();
    let (main, shapes) = (r#"mod shapes;
mod views;
mod more;
use shapes::{Grid, Pair};
use views::Look;
type Result<T = ()> = std::result::Result<T, String>;
impl Pair<i32> { pub fn name(&self) -> &'static str { "whole" } pub fn sum(&self) -> i32 { self.0 + self.1 } }
fn check(n: usize) -> Result { if n > 2 { Err(format!("{n} is too many")) } else { Ok(()) } }
fn main() -> Result {
    let g = Grid { cells: vec![1, 2, 3, 4, 5, 6], width: 3 };
    for row in g.look() { println!("{row:?}"); }
    println!("{} {} {}", Pair(1, 2).name(), Pair(1.5, 2.0).name(), Pair("a", "b").name());
    println!("{} {} {:?}", Pair(1, 2).sum(), Pair(1.5, 2.0).sum(), Pair("a", "b").sum());
    println!("{:?}", shapes::Real::twice(&Pair(1.5, 2.0)));
    println!("{:?} {:?} {}", check(1), check(3), more::count(&g));
    check(2)
}
"#, r#"#[derive(Debug, Clone, Copy)]
pub struct Pair<T = i32>(pub T, pub T);
pub type Real = Pair<f64>;
pub struct Grid<T> { pub cells: Vec<T>, pub width: usize }
impl Pair<f64> { pub fn name(&self) -> &'static str { "real" } pub fn sum(&self) -> f64 { self.0 + self.1 } }
impl Pair<&str> { pub fn name(&self) -> &'static str { "text" } pub fn sum(&self) -> String { self.hidden() } fn hidden(&self) -> String { format!("{}{}", self.0, self.1) } }
"#);
    e.write("main.rs", main);
    e.write("shapes.rs", shapes);
    e.write("views.rs", r#"use crate::shapes::Grid;
impl crate::shapes::Real { pub fn twice(&self) -> Self { Self(self.0 * 2.0, self.1 * 2.0) } }
pub trait Look { type Rows<'a>: Iterator<Item = &'a [i32]> where Self: 'a; fn look(&self) -> Self::Rows<'_>; }
impl Look for Grid<i32> { type Rows<'a> = std::slice::Chunks<'a, i32> where Self: 'a; fn look(&self) -> Self::Rows<'_> { self.cells.chunks(self.width) } }
"#);
    e.write("more.rs", r#"use super::views::Look;
use crate::shapes::*;
pub fn count<L: Look>(l: &L) -> i32 { l.look().map(|r| r.iter().sum::<i32>()).sum::<i32>() + last(Pair(3, 4)) }
fn last(p: Pair) -> i32 { p.sum() }
"#);
    let says = "[1, 2, 3]\n[4, 5, 6]\nwhole real text\n3 3.5 \"ab\"\nPair(3.0, 4.0)\nOk(()) Err(\"3 is too many\") 28\n";
    for mode in [" --no-daemon", "", "", " --release"] { let r = e.pon(&format!("run main.rs{mode}")); assert!(r.code == Some(0) && r.out == says, "{mode}: {r:?}") }
    // The block that comes last in the program now comes first in its file.
    let (first, second) = shapes.split_once("impl Pair<&str>").unwrap();
    let (head, real) = first.split_once("impl Pair<f64>").unwrap();
    e.write("shapes.rs", &format!("{head}impl Pair<&str>{second}impl Pair<f64>{real}"));
    let r = e.pon("run main.rs");
    assert!(r.code == Some(0) && r.out == says, "{r:?}");
    // An alias changes, and its `impl` block is in a file that does not.
    e.write("shapes.rs", &shapes.replace("Real = Pair<f64>", "Real = Pair<f32>"));
    for mode in ["", " --no-daemon"] { let r = e.pon(&format!("run main.rs{mode}")); assert!(r.code == Some(0) && r.out == says, "{mode}: {r:?}") }
    e.write("shapes.rs", &shapes.replace("Real = Pair<f64>", "Real = Pair<&'static str>"));
    for mode in ["", " --no-daemon"] { let r = e.pon(&format!("check main.rs{mode}")); assert!(r.code == Some(1) && r.err.contains("views.rs"), "{mode}: {r:?}") }
    e.write("shapes.rs", shapes);
    // What is private there stays so under its other name.
    for (more, code) in [
        ("pub fn t() -> String { shapes::Pair(\"a\", \"b\").hidden() }", "error[private]"),
        ("impl Pair<f64> { pub fn sum(&self) -> f64 { 0.0 } }", "error[duplicate-name]"),
        ("type P = Pair<f64>; impl P { pub fn sum(&self) -> f64 { 0.0 } }", "error[duplicate-name]"),
    ] {
        e.write("main.rs", &format!("{main}{more}\n"));
        for mode in ["", " --no-daemon"] { let r = e.pon(&format!("check main.rs{mode}")); assert!(r.code == Some(1) && r.err.contains(code), "{more}: {r:?}") }
    }
    e.write("main.rs", main);
    assert_eq!(e.pon("run main.rs").out, says);
}

/// A test that passed counts as long as nothing changes in any of the files that its code comes from. `mock`: then
/// another engine runs the tests, see `Engine::for_tests`.
#[test]
fn passes_hang_on_all_files() {
    for mock in ["", "#[cfg(test)] impl a::T for u8 { fn t(&self) -> i32 { 9 } }\n"] {
        let e = Env::new();
        fs::create_dir_all(e.path("a")).unwrap();
        e.write("main.rs", &format!("mod a;\nmod b;\nuse a::T;\n{mock}fn main() {{ println!(\"{{}}\", 1i32.t() + b::h()); }}\n#[test] fn uses_a() {{ assert_eq!(a::f(), 7); }}\n#[test] fn uses_b() {{ assert_eq!(b::h(), 2); }}\n#[test] fn uses_t() {{ assert!(1i32.t() < 5); }}\n"));
        let (a, c, b) = ("mod c;\nuse c::*;\npub trait T { fn t(&self) -> i32; }\nimpl T for i32 { fn t(&self) -> i32 { 1 } }\npub fn f() -> i32 { N + g() }\n", "pub const N: i32 = 3;\npub fn g() -> i32 { 4 }\n", "pub fn h() -> i32 { 2 }\n#[cfg(test)] mod tests { #[test] fn own() { assert_eq!(super::h(), 2); } }\n");
        for (name, text) in [("a.rs", a), ("a/c.rs", c), ("b.rs", b)] { e.write(name, text) }
        let says = |code: i32, want: &str| { let r = e.pon("test main.rs"); assert!(r.code == Some(code) && r.out.lines().last().is_some_and(|l| l.starts_with(want)), "{want}: {r:?}") };
        says(0, "ok: 4 passed, 0 failed");
        says(0, "ok: 0 passed, 0 failed, 4 skipped");
        // Two files further on: a function, a constant, and what a `*` brings.
        for (to, code, want) in [
            (c.replace("{ 4 }", "{ 2 + 2 }"), 0, "ok: 1 passed, 0 failed, 3 skipped"), (c.replace("= 3", "= 2"), 1, "FAILED: 0 passed, 1 failed, 3 skipped"), (c.into(), 0, "ok: 1 passed, 0 failed, 3 skipped"),
            (c.replace("pub fn g()", "pub fn k() -> i32 { 1 }\npub fn g()"), 0, "ok: 0 passed, 0 failed, 4 skipped"),
        ] { e.write("a/c.rs", &to); says(code, want) }
        e.write("a.rs", &a.replace("{ 1 }", "{ 6 }"));
        says(1, "FAILED: 0 passed, 1 failed, 3 skipped");
        e.write("a.rs", &a.replace("use c::*;", "use c::*;\nfn g() -> i32 { 5 }"));
        says(1, "FAILED: 1 passed, 1 failed, 2 skipped");
        e.write("a.rs", a);
        says(0, "ok: 1 passed, 0 failed, 3 skipped");
        e.write("b.rs", &b.replace("{ 2 }", "{ 3 }"));
        says(1, "FAILED: 0 passed, 2 failed, 2 skipped");
        e.write("b.rs", b);
        says(0, "ok: 2 passed, 0 failed, 2 skipped");
        // The same text in another file.
        fs::remove_file(e.path("b.rs")).unwrap();
        fs::create_dir_all(e.path("b")).unwrap();
        e.write("b/mod.rs", b);
        says(0, "ok: 0 passed, 0 failed, 4 skipped");
        e.write("b/mod.rs", &b.replace("#[test]", "#[test] #[should_panic]"));
        says(1, "FAILED: 0 passed, 1 failed, 3 skipped");
    }
}

/// What is kept of a file with macros is what it would become now: under another name of the program, and where a file that
/// it asks for says something else than before.
#[test]
fn what_macros_made_is_kept_only_as_it_would_be_made() {
    let e = Env::new();
    let modes = ["", "", " --release", " --release", " --no-daemon"];
    e.write("m.rs", "mod b;\nfn main() { println!(\"{} {}\", b::b(), module_path!()); }\n");
    e.write("b.rs", "pub fn b() -> &'static str { module_path!() }\n#[test] fn t() { assert_eq!(b(), \"other::b\"); }\n");
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(e.path("m.rs"), e.path("other.rs")).unwrap();
        for name in ["m", "other", "m", "other"] {
            for mode in modes { let r = e.pon(&format!("run {name}.rs{mode}")); assert_eq!(r.out, format!("{name}::b {name}\n"), "{mode}: {}", r.err) }
            for mode in ["", "", " --no-daemon"] { assert_eq!(e.pon(&format!("test {name}.rs{mode}")).code, Some((name == "m") as i32), "{name} {mode}") }
        }
    }
    // Whether the function hides the macro is only known after `mod child;`, both times.
    let child = "macro_rules! k { () => { println!(\"macro\") } }\npub(crate) use k as m;\n";
    let more = format!("{child}pub fn m() {{}}\n");
    let user = "mod child;\nuse child::m;\npub fn run() { m!(); }\n";
    fs::create_dir_all(e.path("user")).unwrap();
    fs::create_dir_all(e.path("root")).unwrap();
    e.write("u.rs", "mod user;\nmod third;\nfn main() { user::run(); println!(\"{}\", third::N); }\n");
    e.write("user.rs", user);
    e.write("root/main.rs", "mod child;\nmod third;\nuse child::m;\nfn main() { m!(); println!(\"{}\", third::N); }\n");
    let mut round = 0;
    for text in [child, &more, child, &more, &more] {
        round += 1;
        for f in ["user/child.rs", "root/child.rs"] { e.write(f, text) }
        for f in ["third.rs", "root/third.rs"] { e.write(f, &format!("pub const N: i32 = {round};\n")) }
        for f in ["u.rs", "root/main.rs"] {
            for mode in modes {
                let r = e.pon(&format!("run {f}{mode}"));
                if text == child { assert_eq!(r.out, format!("macro\n{round}\n"), "{f}{mode}: {}", r.err) } else { assert!(r.code == Some(1) && r.err.contains("something else has this name"), "{f}{mode} {round}: {r:?}") }
            }
        }
    }
    // The file that asks is another one too now.
    e.write("user.rs", &format!("{user}// more\n"));
    e.write("user/child.rs", child);
    for mode in modes { assert_eq!(e.pon(&format!("run u.rs{mode}")).out, format!("macro\n{round}\n"), "{mode}") }
}

/// The first file alone may lack macros of the others: what it says then does not count.
#[test]
fn macros_of_other_files_come_before_an_error_in_the_first() {
    let e = Env::new();
    for (name, macros, call, other, says) in [
        ("a", "macro_rules! y { () => { include_str!(\"none.txt\") } }", "y!()", "macro_rules! y { () => { \"other\" } }", Ok("other")),
        ("b", "macro_rules! y { ($x:ident) => { 1 } }", "y!(2 + 3)", "macro_rules! y { ($x:expr) => { $x } }", Ok("5")),
        ("c", "macro_rules! y { ($x:ident) => { 1 } }", "y!(2 + 3)", "", Err("no rule")),
        ("d", "", "y!()", "macro_rules! y { () => { y!(1) } }", Err("no rule")),
    ] {
        e.write(&format!("{name}.rs"), &format!("{macros}\n#[macro_use] mod {name}x;\nfn main() {{ println!(\"{{}}\", {call}); }}\n"));
        e.write(&format!("{name}x.rs"), &format!("{other}\n"));
        for mode in [" --no-daemon", "", "", " --release"] {
            let r = e.pon(&format!("run {name}.rs{mode}"));
            match says { Ok(s) => assert_eq!(r.out, format!("{s}\n"), "{name}{mode}: {}", r.err), Err(s) => assert!(r.code == Some(1) && r.err.contains(s), "{name}{mode}: {r:?}") }
        }
    }
    // A file of the tests alone that cannot be read is left to the command, which may be allowed to.
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        e.write("t.rs", "#[cfg(not(debug_assertions))] fn x() {}\n#[cfg(all(test, debug_assertions))] mod tests;\nfn main() {}\n");
        e.write("tests.rs", "#[test] fn t() {}\n");
        assert_eq!(e.pon("test t.rs").code, Some(0));
        fs::set_permissions(e.path("tests.rs"), fs::Permissions::from_mode(0)).unwrap();
        if fs::read(e.path("tests.rs")).is_err() { let r = e.pon("test --time t.rs"); assert!(r.code == Some(1) && r.err.contains("cannot read") && r.err.contains("no background process"), "{r:?}") }
    }
    // Here only a name of the first file is not known before the other one is read.
    e.write("m.rs", "mod c;\nmod s;\nuse s::*;\nmod inner { macro_rules! q { () => { 1 } } pub(crate) use q; pub fn g() -> i32 { q!() } }\nuse c::q;\nfn main() { println!(\"{} {} {}\", q!(), g2(), inner::g()); }\n");
    e.write("c.rs", "macro_rules! q { () => { 5 } }\npub(crate) use q;\n");
    e.write("s.rs", "pub fn g2() -> i32 { 2 }\n");
    for mode in [" --no-daemon", "", " --release"] { let r = e.pon(&format!("run m.rs{mode}")); assert_eq!(r.out, "5 2 1\n", "{mode}: {}", r.err) }
}

/// What a call in a file that is not the main one takes from outside is there anew in each run, though no source
/// file changed: also where the macro stands in one file and the call in another, and while only a third file changes.
#[test]
fn files_and_variables_reach_every_file() {
    let e = Env::new();
    fs::create_dir_all(e.path("deep")).unwrap();
    e.write("m.rs", "#[macro_use] mod a;\nmod b;\nmod deep;\nmod third;\nfn main() { b::show(); deep::show(); println!(\"{}\", third::N); }\n");
    e.write("a.rs", "macro_rules! text { ($f:literal) => { include_str!($f) } }\nmacro_rules! maybe { ($v:literal) => { option_env!($v) } }\n");
    e.write("b.rs", "const T: &str = include_str!(\"t.txt\");\npub fn show() { println!(\"{T} {:?} {} {:?}\", include_bytes!(\"t.txt\"), env!(\"PON_A\"), option_env!(\"PON_B\")); }\n#[test] fn t() { assert_eq!((T, option_env!(\"PON_B\")), (\"one\", Some(\"b\"))); }\n");
    // The folder of a file that is taken in is that of the call, not that of the macro.
    e.write("deep/mod.rs", "pub fn show() { println!(\"{} {:?}\", text!(\"t.txt\"), maybe!(\"PON_B\")); }\n#[test] fn t() { assert_eq!((text!(\"t.txt\"), maybe!(\"PON_B\")), (\"far\", Some(\"b\"))); }\n");
    let with = |mut c: Command, a: Option<&str>, b: Option<&str>| {
        for (name, value) in [("PON_A", a), ("PON_B", b)] { match value { Some(v) => c.env(name, v), None => c.env_remove(name) }; }
        finish(c.stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap())
    };
    // t.txt, deep/t.txt, PON_A and PON_B; nothing where there is no such file or variable.
    let steps = [
        (Some("one"), Some("far"), Some("x"), Some("b")),
        (Some("two"), Some("far"), Some("x"), Some("b")), (None, Some("far"), Some("x"), Some("b")), (Some("one"), Some("far"), Some("x"), Some("b")),
        (Some("one"), Some("away"), Some("x"), Some("b")), (Some("one"), None, Some("x"), Some("b")), (Some("one"), Some("far"), Some("x"), Some("b")),
        (Some("one"), Some("far"), Some("y"), Some("b")), (Some("one"), Some("far"), None, Some("b")), (Some("one"), Some("far"), Some("x"), Some("b")),
        (Some("one"), Some("far"), Some("x"), None), (Some("one"), Some("far"), Some("x"), Some("")), (Some("one"), Some("far"), Some("x"), Some("b")),
    ];
    let mut round = 0;
    for (near, far, a, b) in steps {
        for (file, text) in [("t.txt", near), ("deep/t.txt", far)] { match text { Some(t) => e.write(file, t), None => { let _ = fs::remove_file(e.path(file)); } } }
        // The second time only a third file is another one, so what is kept of those with the calls is asked for.
        for _ in 0..2 {
            round += 1;
            e.write("third.rs", &format!("pub const N: i32 = {round};\n"));
            let mut c = Command::new("rustc");
            c.current_dir(e.path("")).args(["--edition=2024", "-Awarnings", "m.rs", "-o", "reference"]);
            let made = with(c, a, b).code == Some(0);
            assert_eq!(made, near.is_some() && far.is_some() && a.is_some());
            let want = made.then(|| with(Command::new(e.path("reference")), None, None).out);
            // Twice each, as nothing at all changed in between then.
            for mode in ["", "", " --release", " --release", " --no-daemon"] {
                let r = with(e.cmd(&format!("run m.rs{mode}")), a, b);
                match &want {
                    Some(w) => assert_eq!((r.code, &r.out), (Some(0), w), "{mode} {round}: {}", r.err),
                    None => assert!(r.code == Some(1) && r.out.is_empty() && r.err.starts_with("error"), "{mode} {round}: {r:?}"),
                }
            }
            let good = made && near == Some("one") && far == Some("far") && b == Some("b");
            for mode in ["", "", " --no-daemon"] { assert_eq!(with(e.cmd(&format!("test m.rs{mode}")), a, b).code, Some(!good as i32), "{mode} {round}"); }
        }
    }
    // Nothing runs before the variables are there, also if a program can be made without them.
    e.write("o.rs", "#[macro_use] mod a;\nmod p;\nfn main() { p::run() }\n");
    e.write("p.rs", "pub fn run() { println!(\"{:?}\", maybe!(\"PON_A\")); let n = std::fs::read(\"ran\").map_or(0, |r| r.len()); std::fs::write(\"ran\", vec![b'x'; n + 1]).unwrap(); }\n#[test] fn t() { run(); assert_eq!(maybe!(\"PON_A\"), Some(\"b\")); }\n");
    let mut runs = 0;
    for mode in ["", " --release", "", " --no-daemon"] {
        for a in [Some("a"), Some("b"), Some("b"), None, Some("a")] {
            let r = with(e.cmd(&format!("run o.rs{mode}")), a, None);
            runs += 1;
            assert_eq!((r.out, r.code), (format!("{a:?}\n"), Some(0)), "{mode} {}", r.err);
            assert_eq!(fs::read(e.path("ran")).unwrap().len(), runs, "{mode} {a:?}");
        }
    }
    for (a, code) in [("b", 0), ("c", 1), ("b", 0)] { assert_eq!(with(e.cmd("test o.rs"), Some(a), None).code, Some(code)); }
    assert_eq!(fs::read(e.path("ran")).unwrap().len(), runs + 3);
}

/// Programs with macros in several files: what they print, where they panic and which tests fail is as with rustc. Those that begin
/// with `stricter` are refused only here, and with `unsupported`.
fn macros_in_files(part: usize) {
    let e = Env::new();
    let text = include_str!("macros_in_files.txt");
    let places = |r: &Res| r.err.lines().filter_map(|l| l.split_once("panicked at ")).map(|l| l.1.to_string()).collect::<Vec<_>>();
    let failed = |t: &str, end: &str| { let mut v: Vec<_> = t.lines().filter_map(|l| if end.is_empty() { l.strip_prefix("FAILED ")?.split_once(" at ").map(|l| l.0) } else { l.strip_prefix("test ")?.strip_suffix(end) }).map(str::to_string).collect(); v.sort(); v };
    for (n, program) in text.split("//### ").skip(1).enumerate().filter(|p| p.0 % 2 == part) {
        let mut parts = program.split("//## ");
        let title = parts.next().unwrap().trim();
        for p in parts {
            let (name, text) = p.split_once('\n').unwrap();
            let to = format!("p{n}/{name}");
            fs::create_dir_all(e.path(&to).parent().unwrap()).unwrap();
            e.write(&to, text);
        }
        let main = format!("p{n}/main.rs");
        let rust = |args: &[&str], run: &[&str]| {
            let mut c = Command::new("rustc");
            c.current_dir(e.path("")).args(["--edition=2024", "-Awarnings", &main, "-o", "reference"]).args(args);
            let made = finish(c.stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap());
            (made.code == Some(0)).then(|| finish(Command::new(e.path("reference")).args(run).current_dir(e.path("")).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap()))
        };
        for release in [false, true] {
            let want = rust(if release { &["-O"] } else { &[] }, &[]);
            for mode in ["", " --no-daemon"] {
                let r = e.pon(&format!("run {main}{mode}{}", if release { " --release" } else { "" }));
                match &want {
                    _ if title.starts_with("stricter") => assert!(want.is_some() && r.code == Some(1) && r.err.starts_with("error[unsupported]"), "{title}: {r:?}"),
                    Some(w) => assert_eq!((r.code, &r.out, places(&r)), (w.code, &w.out, places(w)), "{title}{mode} {release}: {}", r.err),
                    None => assert!(r.code == Some(1) && r.out.is_empty() && r.err.starts_with("error["), "{title}: {r:?}"),
                }
            }
        }
        if program.contains("#[test]") && let Some(want) = rust(&["--test"], &[]) {
            for mode in ["", " --no-daemon"] {
                let r = e.pon(&format!("test {main}{mode}"));
                assert_eq!((r.code != Some(0), failed(&r.out, "")), (want.code != Some(0), failed(&want.out, " ... FAILED")), "{title}: {r:?}");
            }
        }
    }
}
#[test]
fn macros_in_files_1() { macros_in_files(0) }
#[test]
fn macros_in_files_2() { macros_in_files(1) }

/// A program of several files, with and without the background process, while files come, change and go.
#[test]
fn several_files() {
    let e = Env::new();
    fs::create_dir_all(e.path("src/shapes")).unwrap();
    let both = |args: &str| {
        let (warm, cold) = (e.pon(args), e.pon(&format!("{args} --no-daemon")));
        // `test` may leave out what passed before.
        if !args.starts_with("test") { assert_eq!(warm, cold, "{args}") } else { assert_eq!((warm.code, warm.out.contains("FAILED t")), (cold.code, cold.out.contains("FAILED t"))) }
        cold
    };
    e.write("src/main.rs", "mod shapes;\nmod far { pub mod off; }\nuse shapes::area;\nfn main() {\n    println!(\"{} {}\", area(3), far::off::f(1));\n}\n#[test]\nfn t() { assert_eq!(area(2), 4); }\n");
    e.write("src/shapes.rs", "pub mod round;\n\npub fn area(n: usize) -> i32 { round::sure(n) }\n");
    let gone = both("run src/main.rs");
    assert!(gone.code == Some(1) && gone.err.contains("error[missing-file]") && gone.err.contains(" --> src/main.rs:2:19") && gone.err.contains(" --> src/shapes.rs:1:9")
        && gone.err.contains("`src/shapes/round.rs` or `src/shapes/round/mod.rs`") && gone.err.contains("2 errors in 2 files"), "{gone:?}");
    e.write("src/shapes/round.rs", "// one\npub fn sure(n: usize) -> i32 {\n    let v = [0, 1, 4, 9];\n    v.get(n).copied().unwrap()\n}\n");
    fs::create_dir_all(e.path("src/far")).unwrap();
    e.write("src/far/off.rs", "pub fn f(x: i32) -> i32 { x }\n");
    assert_eq!(both("run src/main.rs").out, "9 1\n");
    assert_eq!(both("test src/main.rs").code, Some(0));
    // A panic names the file of the function, and that of the caller.
    e.write("src/shapes.rs", "pub mod round;\n\npub fn area(n: usize) -> i32 { round::sure(n + 2) }\n");
    let r = both("run src/main.rs");
    assert!(r.code == Some(101) && r.err.contains("src/shapes/round.rs:4:23"), "{r:?}");
    let r = both("run src/main.rs --release");
    assert!(r.code == Some(101) && r.err.contains("src/shapes/round.rs:4:23"), "{r:?}");
    // 2 + 2 is outside of the table, so the test fails now.
    assert_eq!(both("test src/main.rs").code, Some(1));
    // `index` reports the place of its caller, here in another file, as in Rust.
    e.write("src/shapes/round.rs", "pub struct U(pub Vec<i32>);\nimpl std::ops::Index<usize> for U {\n    type Output = i32;\n    fn index(&self, n: usize) -> &i32 { self.0.get(n).unwrap() }\n}\n");
    e.write("src/shapes.rs", "pub mod round;\n\npub fn area(n: usize) -> i32 { let u = round::U(vec![0, 1]); u[n + 2] }\n");
    for args in ["run src/main.rs", "run src/main.rs --release"] {
        let r = both(args);
        assert!(r.code == Some(101) && r.err.contains("src/shapes.rs:3:63") && !r.err.contains("round.rs"), "{r:?}");
    }
    e.write("src/shapes.rs", "pub mod round;\n\npub fn area(n: usize) -> i32 { round::sure(n + 2) }\n");
    // The other form, then both, then with an error in it.
    fs::create_dir_all(e.path("src/shapes/round")).unwrap();
    e.write("src/shapes/round/mod.rs", "pub fn sure(n: usize) -> i32 { n as i32 }\n");
    assert!(both("run src/main.rs").err.contains("error[ambiguous-file]"));
    fs::remove_file(e.path("src/shapes/round.rs")).unwrap();
    assert_eq!(both("run src/main.rs").out, "5 1\n");
    e.write("src/shapes/round/mod.rs", "\u{feff}#!/usr/bin/pon\npub fn sure(n: usize) -> i32 { n }\n");
    let r = both("check src/main.rs --json");
    assert!(r.out.contains("\"file\":\"src/shapes/round/mod.rs\"") && r.out.contains("\"line\":2,\"column\":32"), "{r:?}");
    e.write("src/shapes/round/mod.rs", "pub fn sure(n: usize) -> i32 { n as i32 }\n#[cfg(test)]\nmod tests {\n    #[test]\n    fn ten() { assert_eq!(super::sure(9), 10); }\n}\n");
    let r = both("test src/main.rs --json");
    assert!(r.code == Some(1) && r.out.contains("\"name\":\"shapes::round::tests::ten\",\"status\":\"failed\"") && r.out.contains("\"file\":\"src/shapes/round/mod.rs\",\"line\":5"), "{r:?}");
    // From another folder the names are others, and the program is the same.
    let mut c = e.cmd("run main.rs");
    let r = finish(c.current_dir(e.path("src")).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap());
    assert_eq!((r.code, &*r.out), (Some(0), "5 1\n"));
    e.write("src/far/off.rs", "pub fn f(x: i32) -> i32 { x / (x - 1) }\n");
    assert!(both("run src/main.rs").err.contains("src/far/off.rs:1:27"));
    // Not text, not a file, and not for us.
    fs::write(e.path("src/far/off.rs"), b"pub fn f\xff").unwrap();
    assert!(both("run src/main.rs").err.contains("`src/far/off.rs` is not valid UTF-8 at byte 8"));
    fs::remove_file(e.path("src/far/off.rs")).unwrap();
    fs::create_dir_all(e.path("src/far/off.rs")).unwrap();
    assert!(both("run src/main.rs").err.contains("cannot read src/far/off.rs"));
}
#[cfg(target_os = "linux")]
#[test]
fn linux_review_fixes_lx01_to_lx05_and_relro() {
    let e = Env::new();
    // lx01: cbrt/cbrtf match rustc bit-for-bit in both debug and release.
    e.write("lx01.rs", r#"fn main() {
    println!("{} {}", 0.1f64.cbrt(), 5.0f64.cbrt());
    let x = 0.4117825686931014f64;
    println!("{:x}", x.cbrt().to_bits());
    let mut rng = 0x9e3779b97f4a7c15u64;
    let mut h = 0u64;
    for _ in 0..4000 {
        rng ^= rng << 13; rng ^= rng >> 7; rng ^= rng << 17;
        let f = f64::from_bits(rng);
        if f.is_finite() { h = h.wrapping_mul(31).wrapping_add(f.cbrt().to_bits()); }
        let f32v = f32::from_bits(rng as u32);
        if f32v.is_finite() { h = h.wrapping_mul(31).wrapping_add(f32v.cbrt().to_bits() as u64); }
    }
    println!("{h:x}");
}
"#);
    let r_bin = e.path("lx01_rust");
    assert!(Command::new("rustc").args(["--edition=2024", "-O", "-Awarnings"]).arg(e.path("lx01.rs")).arg("-o").arg(&r_bin).status().unwrap().success());
    let want = String::from_utf8(Command::new(&r_bin).output().unwrap().stdout).unwrap();
    let modes: &[&str] = if cfg!(target_arch = "aarch64") {
        &["run --no-daemon lx01.rs", "run --no-daemon --release lx01.rs"]
    } else {
        &["run --no-daemon lx01.rs"]
    };
    for &args in modes {
        let r = e.pon(args);
        assert_eq!(r.code, Some(0), "{args}: {r:?}");
        assert_eq!(r.out, want, "lx01 mismatch ({args})");
    }

    // lx02: signal 29 (SIGIO) and 30 (SIGPWR) names.
    e.write("lx02.rs", r#"fn main() {
    for s in [29, 30] {
        println!("{}", std::process::Command::new("sh").arg("-c").arg(format!("kill -{s} $$")).status().unwrap());
    }
}
"#);
    let r = e.pon("run --no-daemon lx02.rs");
    assert_eq!(r.code, Some(0), "lx02: {r:?}");
    assert_eq!(r.out, "signal: 29 (SIGIO)\nsignal: 30 (SIGPWR)\n");

    // lx03 + ly01 + ly04: ENOEXEC /bin/sh fallback ONLY when program has no `/` and PATH changed;
    // empty PATH entry passes bare name (`scr`), not `./scr`.
    e.write("lx03.rs", r##"use std::process::Command;
fn main() {
    std::fs::write("lx03-script", "echo from script $1\n").unwrap();
    Command::new("chmod").arg("755").arg("lx03-script").status().unwrap();
    std::fs::write("lx03-shebang", "#!/bin/sh\necho $0\n").unwrap();
    Command::new("chmod").arg("755").arg("lx03-shebang").status().unwrap();
    println!("{:?}", Command::new("./lx03-script").arg("ok").status().map(|s| s.code()).map_err(|e| e.raw_os_error()));
    println!("{:?}", Command::new("./lx03-script").arg("ok").env("OTHER", "1").status().map(|s| s.code()).map_err(|e| e.raw_os_error()));
    println!("{:?}", Command::new("lx03-script").arg("via_path").env("PATH", ".").output().map(|o| String::from_utf8(o.stdout).unwrap()).map_err(|e| e.kind()));
    println!("{:?}", Command::new("lx03-shebang").env("PATH", "").output().map(|o| String::from_utf8(o.stdout).unwrap()).map_err(|e| e.kind()));
}
"##);
    let r = e.pon("run --no-daemon lx03.rs");
    assert_eq!(r.code, Some(0), "lx03/ly01/ly04: {r:?}");
    assert_eq!(r.out, "Err(Some(8))\nErr(Some(8))\nOk(\"from script via_path\\n\")\nOk(\"lx03-shebang\\n\")\n");

    // lx04: empty TMPDIR returns empty PathBuf, matching rustc.
    e.write("lx04.rs", "fn main() { println!(\"{:?}\", std::env::temp_dir()); }\n");
    let b = e.pon("build --no-daemon lx04.rs -o lx04_bin");
    assert_eq!(b.code, Some(0), "lx04 build: {b:?}");
    let out = Command::new(e.path("lx04_bin")).env("TMPDIR", "").output().unwrap();
    assert!(out.status.success());
    assert_eq!(String::from_utf8(out.stdout).unwrap(), "\"\"\n");

    // lx05 + ly02 + ly05 + ly06 + lz01 + lz02 + lz03 + lz05 + RELRO: metadata + hypot + pow + current_dir
    // + ErrorKind texts + ENOTDIR/NUL propagation, requiring only GLIBC_2.17 (2.27/2.29 WEAK only),
    // with PT_GNU_RELRO + BIND_NOW and RW PT_DYNAMIC inside RELRO.
    e.write("lx05.rs", r#"use std::process::Command;
fn main() {
    let m = std::fs::metadata("lx05.rs").unwrap();
    let st = Command::new("pwd").current_dir("/").output().unwrap();
    let e1 = Command::new("/etc/passwd/x").status().map_err(|e| e.raw_os_error()).err();
    let e2 = Command::new("/etc/passwd/x").current_dir("/").status().map_err(|e| e.raw_os_error()).err();
    let e3 = Command::new("passwd/x").current_dir("/etc").status().map_err(|e| e.raw_os_error()).err();
    let e4 = Command::new("nothing").env("PATH", "/bin:/etc/passwd").status().map_err(|e| e.raw_os_error()).err();
    let e5 = Command::new("nothing").env("PATH", "/bin:/etc/passwd").current_dir("/").status().map_err(|e| e.raw_os_error()).err();
    let nul = String::from_utf8(vec![97, 0, 98]).unwrap();
    let e6 = Command::new("true").current_dir(nul).status().unwrap_err().to_string();
    println!("{} {} {} {} {} {} {}",
        m.is_file(), m.len() > 0, 3.0f64.hypot(4.0), 2.0f64.powf(3.0),
        String::from_utf8(st.stdout).unwrap().trim(),
        std::io::Error::from_raw_os_error(5).kind(),
        std::io::Error::from_raw_os_error(115).kind());
    println!("{e1:?} {e2:?} {e3:?} {e4:?} {e5:?} | {e6}");
}
"#);
    let b = e.pon("build --no-daemon --release lx05.rs -o lx05_bin");
    assert_eq!(b.code, Some(0), "lx05 build: {b:?}");
    let out = Command::new(e.path("lx05_bin")).current_dir(e.path(".")).output().unwrap();
    assert!(out.status.success(), "lx05 run: {out:?}");
    assert_eq!(
        String::from_utf8(out.stdout).unwrap(),
        "true true 5 8 / input/output error in progress\nSome(Some(20)) Some(Some(20)) Some(Some(20)) Some(Some(20)) Some(Some(20)) | nul byte found in provided data\n"
    );
    let elf_info = String::from_utf8(
        Command::new("readelf").args(["-l", "-d", "-V", "-W"]).arg(e.path("lx05_bin")).output().unwrap().stdout
    ).unwrap();
    assert!(elf_info.contains("GNU_RELRO"), "missing PT_GNU_RELRO:\n{elf_info}");
    assert!(elf_info.contains("BIND_NOW"), "missing BIND_NOW:\n{elf_info}");
    for ver in ["GLIBC_2.33", "GLIBC_2.34", "GLIBC_2.35", "GLIBC_2.38"] {
        assert!(!elf_info.contains(ver), "unexpected {ver}:\n{elf_info}");
    }
    for line in elf_info.lines().filter(|l| l.contains("Name: GLIBC_2.27") || l.contains("Name: GLIBC_2.29")) {
        assert!(line.contains("Flags: WEAK"), "expected WEAK version flag on:\n{line}\nfull:\n{elf_info}");
    }
}

/// `#[cfg(..)]`, `cfg_attr` and `cfg!(..)` say the same as in rustc on this machine, for each way to build.
#[test]
fn each_way_to_build_has_its_own_program() {
    let e = Env::new();
    let src = r##"#![allow(dead_code)]
#[cfg(debug_assertions)] const MODE: &str = "debug";
#[cfg(not(debug_assertions))] const MODE: &str = "release";
const FAST: bool = cfg!(not(debug_assertions));
#[cfg(unix)] fn system() -> &'static str { "unix" }
#[cfg(windows)] fn system() -> &'static str { "windows" }
struct S { a: i32, #[cfg(debug_assertions)] seen: i32, #[cfg(any(target_os = "linux", target_os = "macos"))] b: i32 }
enum E { A, #[cfg(test)] Test(i32), #[cfg(all(not(test), target_pointer_width = "64"))] B }
#[cfg_attr(all(), derive(Debug, Clone))] #[cfg_attr(any(), derive(Nothing))] struct T { x: u8 }
macro_rules! named { ($n:ident, $v:expr) => { #[cfg(debug_assertions)] fn $n() -> (i32, bool) { ($v, cfg!(test)) } #[cfg(not(debug_assertions))] fn $n() -> (i32, bool) { (-$v, cfg!(test)) } } }
named!(made, 7);
fn all(#[cfg(any())] gone: Nothing, x: i32) -> i32 { x }
fn answer() -> i32 { if cfg!(test) { 1 } else { 2 } }
fn what(e: &E) -> i32 { match e { E::A => 1, #[cfg(test)] E::Test(n) => *n, #[cfg(not(test))] E::B => 3 } }
fn main() {
    let s = S { a: 1, #[cfg(debug_assertions)] seen: 2, #[cfg(any(target_os = "linux", target_os = "macos"))] b: 3 };
    #[cfg(debug_assertions)] println!("seen {}", s.seen);
    #[cfg(target_os = "linux")] { println!("linux {}", s.b); }
    #[cfg(target_os = "macos")] println!("macos {}", s.b);
    #[cfg(windows)] println!("windows");
    let v = [1, #[cfg(target_arch = "aarch64")] 64, #[cfg(target_arch = "x86_64")] 86, #[cfg(target_endian = "big")] 0];
    #[cfg(not(test))] println!("{}", what(&E::B));
    println!("{} {MODE} {FAST} {} {:?} {:?} {:?}", s.a, system(), v, T { x: 1 }.clone(), made());
    println!("{} {} {}", all(#[cfg(any())] nothing(), 5), cfg!(target_family = "unix"), cfg!(feature = "x"));
    println!("{} {}", what(&E::A), answer());
    assert!(cfg!(debug_assertions), "not in {}", MODE);
    let none: Option<i32> = None; #[cfg(all(unix, not(unix)))] let none = Some(1);
    none.unwrap();
}
#[test] fn for_tests() { assert_eq!((answer(), what(&E::Test(5)), made().1), (1, 5, true)); }
"##;
    e.write("ways.rs", src);
    let rust = |more: &[&str]| {
        let r = Command::new("rustc").current_dir(e.path(".")).args(["--edition=2024", "-Awarnings", "ways.rs", "-o", "reference"]).args(more).output().unwrap();
        assert!(r.status.success(), "{}", String::from_utf8_lossy(&r.stderr));
        let r = Command::new(e.path("reference")).output().unwrap();
        let err = String::from_utf8_lossy(&r.stderr).into_owned();
        (r.status.code(), String::from_utf8_lossy(&r.stdout).into_owned(), err.split("panicked at ").nth(1).map(|p| p.split("\nnote").next().unwrap().to_string()))
    };
    let pon = |args: &str| { let r = e.pon(args); (r.code, r.out, r.err.split("panicked at ").nth(1).map(|p| p.split("\nnote").next().unwrap().trim_end().to_string())) };
    let (debug, release) = (rust(&[]), rust(&["-O"]));
    assert_eq!((debug.0, release.0, rust(&["--test"]).0), (Some(101), Some(101), Some(0)));
    assert_ne!(debug.1, release.1);
    // The background process changes from one to the other and back.
    for _ in 0..2 {
        assert_eq!(pon("run ways.rs"), debug);
        assert_eq!(pon("run ways.rs --release"), release);
        let r = e.pon("test ways.rs");
        assert!(r.code == Some(0) && r.out.starts_with("ok: "), "{r:?}");
        assert_eq!(e.pon("check ways.rs").code, Some(0));
    }
    assert_eq!(pon("run ways.rs --no-daemon"), debug);
    assert_eq!(pon("run ways.rs --release --no-daemon"), release);
    assert!(e.pon("test ways.rs --no-daemon").out.starts_with("ok: 1 passed"));
    // An edit is seen in each; then one that is wrong only for tests, and one only in `--release`.
    e.write("ways.rs", &src.replace("{ 2 }", "{ 4 }"));
    assert_eq!(pon("run ways.rs").1, debug.1.replace("1 2\n", "1 4\n"));
    assert_eq!(pon("run ways.rs --release").1, release.1.replace("1 2\n", "1 4\n"));
    e.write("ways.rs", &src.replace("E::Test(n) => *n", "E::Test(n) => n"));
    assert_eq!(pon("run ways.rs"), debug);
    for c in ["test", "check"] {
        let r = e.pon(&format!("{c} ways.rs"));
        assert!(r.code == Some(1) && r.err.contains("error[type-mismatch]") && r.err.contains("this is so only for `test`"), "{r:?}");
    }
    e.write("ways.rs", &src.replace("MODE: &str = \"release\"", "MODE: &str = 1"));
    assert_eq!(pon("run ways.rs"), debug);
    let r = e.pon("run ways.rs --release");
    assert!(r.code == Some(1) && r.err.contains("error[type-mismatch]") && r.err.contains("ways.rs:3:"), "{r:?}");
    // Without any of it, and with it again.
    e.write("ways.rs", "fn main() { println!(\"plain\"); }");
    assert_eq!(pon("run ways.rs --release").1, "plain\n");
    e.write("ways.rs", src);
    assert_eq!(pon("run ways.rs"), debug);
}

/// What is asked for is the machine that the program is for.
#[test]
fn conditions_are_those_of_the_target() {
    let e = Env::new();
    e.write("t.rs", "#[cfg(target_os = \"linux\")] const T: &str = \"[made for linux]\";\n#[cfg(target_os = \"macos\")] const T: &str = \"[made for macos]\";\n#[cfg(windows)] const T: &str = \"[made for windows]\";\n#[cfg(target_arch = \"x86_64\")] const A: &str = \"[on x86_64]\";\n#[cfg(target_arch = \"aarch64\")] const A: &str = \"[on aarch64]\";\nfn main() { println!(\"{T}{A}\"); }\n");
    for (target, os, arch) in [("aarch64-apple-darwin", "macos", "aarch64"), ("aarch64-unknown-linux-gnu", "linux", "aarch64"), ("x86_64-unknown-linux-gnu", "linux", "x86_64"), ("x86_64-pc-windows-msvc", "windows", "x86_64")] {
        let r = e.pon(&format!("build t.rs --target {target} -o made"));
        assert_eq!(r.code, Some(0), "{target}: {r:?}");
        let made = [e.path("made"), e.path("made.exe")].into_iter().find_map(|p| { let b = fs::read(&p).ok()?; fs::remove_file(p).unwrap(); Some(b) }).unwrap();
        let has = |t: &str| made.windows(t.len()).any(|w| w == t.as_bytes());
        for o in ["linux", "macos", "windows"] { assert_eq!(has(&format!("[made for {o}]")), o == os, "{target} {o}"); }
        for a in ["x86_64", "aarch64"] { assert_eq!(has(&format!("[on {a}]")), a == arch, "{target} {a}"); }
    }
}

/// `include_str!` and `include_bytes!` read beside the file, again after each change, wherever `pon` is called.
#[test]
fn files_are_taken_in() {
    let e = Env::new();
    fs::create_dir_all(e.path("in/deep")).unwrap();
    e.write("in/a.txt", "one\n\"two\" {x} é\n");
    e.write("in/deep/b.bin", "\u{1}\u{2}abc");
    e.write("in/p.rs", "const TEXT: &str = include_str!(\"a.txt\");\nstatic B: &[u8; 5] = include_bytes!(\"deep/b.bin\");\nmacro_rules! m { ($f:literal) => { include_str!($f) } }\nfn main() { print!(\"{TEXT}\"); println!(\"{:?} {}\", B, B.len()); println!(\"{} {} {}\", m!(\"a.txt\").len(), include_str!(\"../in/deep/b.bin\").len(), file!()); println!(\"{}\", module_path!()); println!(\"{} {} {}\", a::b::f(), concat!(module_path!(), \"::\", line!()), std::line!()); a::log(); mod inner { pub mod deep { pub fn f() -> &'static str { module_path!() } } pub fn f() -> &'static str { mod inner { pub fn f() -> &'static str { module_path!() } } inner::f() } } println!(\"{} {}\", inner::f(), inner::deep::f()); }\nmacro_rules! log { ($($a:tt)*) => { println!(\"{} {}: {}\", module_path!(), line!(), format!($($a)*)) } }\nmod a { pub mod b { pub fn f() -> &'static str { module_path!() } } pub fn log() { log!(\"up {}\", 1); } }\n");
    let rust = |dir: &str, file: &str| {
        let r = Command::new("rustc").current_dir(e.path(dir)).args(["--edition=2024", "-Awarnings", file, "-o", e.path("reference").to_str().unwrap()]).output().unwrap();
        assert!(r.status.success(), "{}", String::from_utf8_lossy(&r.stderr));
        String::from_utf8(Command::new(e.path("reference")).output().unwrap().stdout).unwrap()
    };
    for mode in ["", " --release", " --no-daemon"] { let r = e.pon(&format!("run in/p.rs{mode}")); assert_eq!(r.out, rust(".", "in/p.rs"), "{}", r.err); }
    let r = finish(e.cmd("run p.rs").current_dir(e.path("in")).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap());
    assert_eq!(r.out, rust("in", "p.rs"), "{}", r.err);
    e.write("in/a.txt", "changed");
    let r = e.pon("run in/p.rs");
    assert_eq!(r.out, rust(".", "in/p.rs"), "{}", r.err);
    assert!(r.out.starts_with("changed"));
    fs::remove_file(e.path("in/a.txt")).unwrap();
    let r = e.pon("run in/p.rs");
    assert!(r.code == Some(1) && r.err.contains("a.txt"), "{r:?}");
    // A link: the files are those next to it, not where it leads to. And what looks like `{x}` in how a character is written.
    e.write("in/deep/m.rs", "fn main() { println!(\"{}\", include_str!(\"n.txt\")); println!(\"{:?}\", include_str!(\"n.txt\")); }\n");
    e.write("in/deep/n.txt", "far");
    e.write("in/n.txt", "\u{feff}near \u{200b}\u{1b}");
    std::os::unix::fs::symlink("deep/m.rs", e.path("in/m.rs")).unwrap();
    for file in ["in/m.rs", "in/deep/m.rs", "in/deep/../m.rs"] {
        let want = rust(".", file);
        for mode in ["", " --release", " --no-daemon"] { let r = e.pon(&format!("run {file}{mode}")); assert_eq!(r.out, want, "{file}{mode} {}", r.err); }
    }
}

/// `{:x?}` is only for the value it is written for, whoever writes that.
#[test]
fn hexadecimal_debug_stays_with_its_value() {
    let e = Env::new();
    e.write("x.rs", r#"use std::fmt;
struct P(i32);
impl fmt::Debug for P { fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result { fmt::Debug::fmt(&self.0, f) } }
struct D(u128);
impl fmt::Debug for D { fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result { write!(f, "{:?},", self.0)?; fmt::Debug::fmt(&self.0, f) } }
#[derive(Debug)] struct Q { a: i32, p: P, d: Option<D> }
fn main() {
    println!("{:?} {:x?} {:?} {:#X?}", P(255), P(255), P(255), P(255));
    println!("{:x?} {:?} {}", D(255), D(255), format!("{:?} {:X?} {:?}", P(171), D(171), P(171)));
    let q = Q { a: 255, p: P(254), d: Some(D(10)) };
    println!("{:x?} {:?} {:#?} {:#x?}", q, q, q, q);
    println!("{:08x?} {:08.3?} {:+?} {:?}", P(255), P(255), P(255), vec![P(11)]);
    eprintln!("{:?} {:x?} {:?}", P(255), P(255), P(255));
    println!("{:?}", P(255));
}
"#);
    let r = Command::new("rustc").current_dir(e.path(".")).args(["--edition=2024", "-Awarnings", "x.rs", "-o", "reference"]).output().unwrap();
    assert!(r.status.success(), "{r:?}");
    let want = Command::new(e.path("reference")).output().unwrap();
    for mode in ["", " --release"] {
        let r = e.pon(&format!("run x.rs --no-daemon{mode}"));
        assert_eq!((r.out, r.err), (String::from_utf8(want.stdout.clone()).unwrap(), String::from_utf8(want.stderr.clone()).unwrap()));
    }
}

/// `env!` and `option_env!` see the variables of each command, and what it compiled before with others is not taken.
#[test]
fn variables_of_each_command() {
    let e = Env::new();
    e.write("v.rs", "const A: &str = env!(\"PON_A\", \"say who\");\nfn main() { println!(\"{A} {:?} {}\", option_env!(\"PON_B\"), concat!(env!(\"PON_A\"), \"!\")); }\n#[test] fn t() { assert_eq!(option_env!(\"PON_B\"), Some(\"b\")); }\n");
    let with = |command: &str, a: Option<&str>, b: Option<&str>| {
        let mut c = e.cmd(command);
        for (name, value) in [("PON_A", a), ("PON_B", b)] { match value { Some(v) => c.env(name, v), None => c.env_remove(name) }; }
        finish(c.stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap())
    };
    for mode in ["", " --release", " --no-daemon"] {
        for (a, b, out) in [("x", None, "x None x!\n"), ("y=\"é\"\n", Some(""), "y=\"é\"\n Some(\"\") y=\"é\"\n!\n"), ("x", Some("b"), "x Some(\"b\") x!\n")] {
            let r = with(&format!("run v.rs{mode}"), Some(a), b);
            assert_eq!((r.out.as_str(), r.code), (out, Some(0)), "{mode}: {}", r.err);
        }
    }
    for mode in ["", " --no-daemon"] {
        assert_eq!(with(&format!("check v.rs{mode}"), Some("x"), None).code, Some(0));
        let r = with(&format!("check v.rs{mode}"), None, None);
        assert!(r.code == Some(1) && r.err.contains("say who") && !r.err.contains("no background"), "{r:?}");
        assert_eq!(with(&format!("test v.rs{mode}"), Some("x"), Some("b")).code, Some(0));
        assert_eq!(with(&format!("test v.rs{mode}"), Some("x"), Some("c")).code, Some(1));
        assert_eq!(with(&format!("test v.rs{mode}"), Some("x"), Some("b")).code, Some(0));
        assert_eq!(with(&format!("build v.rs -o v{mode}"), Some("z"), None).code, Some(0));
        assert_eq!(String::from_utf8(Command::new(e.path("v")).env("PON_A", "other").output().unwrap().stdout).unwrap(), "z None z!\n");
    }
    // Nothing runs before the variables are there, also if a program can be made without them.
    e.write("o.rs", "fn main() { println!(\"{:?}\", option_env!(\"PON_A\")); std::fs::OpenOptions::new().append(true).create(true).open(\"ran\").unwrap(); let n = std::fs::read(\"ran\").unwrap().len(); std::fs::write(\"ran\", vec![b'x'; n + 1]).unwrap(); }\n#[test] fn t() { main(); assert_eq!(option_env!(\"PON_A\"), Some(\"b\")); }\n");
    let mut runs = 0;
    for mode in ["", " --release", "", " --no-daemon"] {
        for a in ["a", "b", "b", "a"] {
            let r = with(&format!("run o.rs{mode}"), Some(a), None);
            runs += 1;
            assert_eq!((r.out, r.code), (format!("Some(\"{a}\")\n"), Some(0)), "{mode} {}", r.err);
            assert_eq!(fs::read(e.path("ran")).unwrap().len(), runs, "{mode} {a}");
        }
    }
    for (a, code) in [("b", 0), ("c", 1), ("b", 0)] { assert_eq!(with("test o.rs", Some(a), None).code, Some(code)) }
    assert_eq!(fs::read(e.path("ran")).unwrap().len(), runs + 3);
    // It stays with the background process.
    let r = with("check v.rs --time", Some("x"), None);
    assert!(r.err.contains("(background process)"), "{r:?}");
}

#[cfg(target_os = "macos")]
#[test]
fn resolver_runs_in_a_fresh_process() {
    let e = Env::new();
    e.write("lookup.rs", r#"
        use std::net::ToSocketAddrs;
        fn lookup() {
            // Leading zero selects getaddrinfo instead of the Rust IP parser.
            let addr = "127.0.0.01:0".to_socket_addrs().unwrap().next().unwrap();
            assert!(addr.ip().is_loopback());
            assert_eq!(addr.port(), 0);
        }
        fn main() { lookup(); println!("loopback"); }
        #[test] fn resolves() { lookup(); }
    "#);
    for cmd in ["run lookup.rs", "run lookup.rs --no-daemon", "test lookup.rs", "test lookup.rs --no-daemon"] {
        let r = e.pon(cmd);
        assert_eq!(r.code, Some(0), "{cmd} {r:?}");
        if cmd.starts_with("run") { assert_eq!(r.out, "loopback\n"); }
    }
}
