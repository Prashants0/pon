//! The side the user runs: hands the command to the background process, and
//! does the work itself whenever that is not possible.
use crate::exec::{self, Cmd, Request};
use crate::package::{Goal, Trouble, shown};
use crate::{background, report, sys};
use std::fs::File;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

pub struct Options { pub req: Request, pub out: Option<PathBuf>, pub no_daemon: bool, /** What is meant, if no file was named. */ pub goals: Vec<Goal>, /** Say nothing of a program that was built. */ pub quiet: bool }

/// Where `build` puts a program of a package.
pub fn usual_output(g: &Goal, release: bool, target: pon_ir::Platform) -> PathBuf {
    let mut p = g.top.join("target/pon");
    if target != pon_ir::Platform::host() { p.push(target.triple()) }
    p.push(if release { "release" } else { "debug" });
    p.push(&g.name);
    if target.os() == pon_ir::Os::Windows { p.with_added_extension("exe") } else { p }
}

/// What is wrong with a package.
pub fn trouble(json: bool, t: &Trouble) -> i32 {
    let Some(at) = t.at.filter(|at| at.1 > at.0) else { return fail(json, t.code, &if json { t.message.clone() } else { format!("{}\n --> {}", t.message, t.file) }, Some(&t.file)) };
    let diags = [pon_ir::Diag { code: t.code, message: t.message.clone(), start: at.0, end: at.1, fix: None }];
    let text = report::Text::one(&t.file, &t.text);
    print(if json { 1 } else { 2 }, if json { report::json(&diags, &text) } else { report::human(&diags, &text) }.as_bytes());
    2
}

/// Let the program find what cargo tells one about its package. `CARGO` itself is not there, as no cargo is.
fn tell(process: &mut Vec<u8>, about: &[(Box<str>, Box<str>)]) {
    let about = about.iter().filter(|v| !matches!(&*v.0, "CARGO_CRATE_NAME" | "CARGO_BIN_NAME"));
    #[cfg(windows)]
    {
        let _ = process;
        // SAFETY: on Windows, any thread may do this at any time.
        for (n, v) in about { unsafe { std::env::set_var(&**n, &**v) } }
    }
    #[cfg(unix)]
    {
        // See `parse` in main.rs: the arguments, the variables, what a file may be, where the variables begin, and the limits.
        let to = process.len() - pon_link::limits_of(process).len() - 4 - size_of_val(&crate::sys::current_umask());
        let from = u32::from_le_bytes(process[process.len() - pon_link::limits_of(process).len() - 4..][..4].try_into().expect("4 bytes")) as usize;
        let about: Vec<_> = about.collect();
        let mut all = vec![];
        for v in process[from..to].split_inclusive(|b| *b == 0) {
            if !about.iter().any(|(n, _)| v.strip_prefix(n.as_bytes()).is_some_and(|v| v.starts_with(b"="))) { all.extend_from_slice(v) }
        }
        for (n, v) in about { all.extend_from_slice(format!("{n}={v}\0").as_bytes()) }
        process.splice(from..to, all);
    }
}

/// What was asked for, for one file or for all that a package has.
pub fn run(mut o: Options, began: Instant) -> i32 {
    let goals = std::mem::take(&mut o.goals);
    if goals.is_empty() && !o.req.file.is_empty() { return one(&o, None, began, &mut |t| t).0 }
    let start = std::env::current_dir();
    let (asked, json) = (o.req.cmd, o.req.json);
    let (mut code, mut examples, mut told, mut made) = (0, 0, std::collections::HashSet::new(), std::collections::HashMap::new());
    // What is wrong in a library is wrong for all that use it, but is said once.
    let mut once = |t: String| {
        let mut out = String::new();
        let mut parts: Vec<&str> = vec![];
        let mut from = 0;
        for (i, _) in t.match_indices(if json { "{\"type\":" } else { "error[" }) { if i > from && t.as_bytes()[i - 1] == b'\n' { parts.push(&t[from..i]); from = i } }
        parts.push(&t[from..]);
        for p in parts { if !(p.starts_with("error[") || p.starts_with("{\"type\":\"error\"")) || told.insert(p.to_string()) { out.push_str(p) } }
        out
    };
    if goals.is_empty() && !json { print(2, format!("nothing to {} here\n", match asked { Cmd::Check => "check", Cmd::Test => "test", _ => "build" }).as_bytes()) }
    let many = goals.iter().filter(|g| !g.only_check).count() > 1;
    for g in &goals {
        // The programs that these tests start. To look at the tests, their names are enough.
        let mut bins = vec![];
        for b in &g.bins {
            let to = usual_output(b, o.req.release, o.req.target);
            let done = if asked == Cmd::Check { 0 } else { *made.entry(to.clone()).or_insert_with(|| {
                if let Ok(s) = &start { let _ = std::env::set_current_dir(s); }
                let req = Request { cmd: Cmd::Build, file: shown(&b.file), crates: b.crates.clone(), ..o.req.clone() };
                one(&Options { req, out: None, no_daemon: o.no_daemon, goals: vec![], quiet: true }, Some(b), began, &mut once).0
            }) };
            code = code.max(done);
            if done == 0 { bins.push((format!("CARGO_BIN_EXE_{}", b.name).into_boxed_str(), start.as_ref().map_or(to.clone(), |s| s.join(&to)).to_string_lossy().into())) }
        }
        if bins.len() < g.bins.len() { continue }
        let mut g = g.clone();
        if !bins.is_empty() { g.crates.is.variables = g.crates.is.variables.iter().cloned().chain(bins).collect() }
        let g = &g;
        o.req.cmd = if g.only_check { Cmd::Check } else { asked };
        o.quiet = g.only_check;
        (o.req.file, o.req.crates) = (shown(&g.file), g.crates.clone());
        // As in cargo, tests run in the folder of their package.
        let mut folder = Path::new("");
        if o.req.cmd == Cmd::Test {
            let (file, crates) = g.moved();
            (o.req.file, o.req.crates) = (shown(&file), crates);
            folder = &g.folder;
        }
        if asked == Cmd::Test && let Err(e) = start.as_ref().map_or_else(|e| Err(io::Error::from(e.kind())), |s| std::env::set_current_dir(s.join(folder))) {
            return fail(json, "cannot-read", &format!("cannot enter {}: {e}", folder.display()), None);
        }
        if matches!(o.req.cmd, Cmd::Run | Cmd::Test) { tell(&mut o.req.process, &g.crates.is.variables) }
        if o.req.cmd == Cmd::Test && !json && many { print(1, format!("tests of {} ({})\n", o.req.crates.shown(&o.req.file), g.package).as_bytes()) }
        let done = one(&o, Some(g), began, &mut once);
        code = code.max(done.0);
        examples += done.1;
        if asked == Cmd::Build && g.only_check && done.0 == 0 && !json { print(2, format!("checked {}: a library makes no program\n", g.name).as_bytes()) }
    }
    if asked == Cmd::Test && examples > 0 {
        let m = format!("{examples} example{} in doc comments {} not run; Pon does not support them yet", if examples == 1 { "" } else { "s" }, if examples == 1 { "was" } else { "were" });
        if json { print(1, format!("{{\"type\":\"note\",\"message\":{}}}\n", report::json_str(&m)).as_bytes()) } else { print(2, format!("{m}\n").as_bytes()) }
    }
    code
}

/// Its exit code, and how many examples there are in doc comments.
fn one(o: &Options, goal: Option<&Goal>, began: Instant, once: &mut dyn FnMut(String) -> String) -> (i32, usize) {
    let req = &o.req;
    let opened = File::open(&req.file).and_then(|f| {
        let m = f.metadata()?;
        if m.is_dir() { return Err(io::ErrorKind::IsADirectory.into()); }
        Ok((f, m))
    });
    let (mut file, meta) = match opened {
        Ok(f) => f,
        Err(e) => return (fail(req.json, "cannot-read", &format!("cannot read {}: {e}", req.file), Some(&req.file)), 0),
    };
    let target = match (req.cmd, output_path(o, goal, &meta)) {
        (Cmd::Build, Ok(p)) => Some(p),
        (Cmd::Build, Err(e)) => return (fail(req.json, "bad-output", &e, Some(&req.file)), 0),
        _ => None,
    };

    let mut mode = "background process".to_string();
    // Pipes and the like can be read only once, and maybe slowly: do those here.
    let answer = if o.no_daemon { Err("--no-daemon".to_string()) }
        else if req.target != pon_ir::Platform::host() { Err("cross-target".into()) }
        else if !meta.is_file() { Err("not a regular file".into()) }
        else { background::ask(req, &file) };
    let mut done = match answer {
        Ok(d) => d,
        Err(why) => {
            mode = format!("no background process: {why}");
            let t = Instant::now();
            // A pipe is read only here and only once. The background process may have moved a file's position.
            let read = if meta.is_file() {
                let _ = io::Seek::rewind(&mut file);
                crate::files::source(Path::new(&req.file), &file)
            } else {
                let mut bytes = vec![];
                file.read_to_end(&mut bytes).map(|_| bytes)
            };
            let source = match read {
                Ok(bytes) => bytes,
                Err(e) => return (fail(req.json, "cannot-read", &format!("cannot read {}: {e}", req.file), Some(&req.file)), 0),
            };
            exec::direct(req, source, t.elapsed())
        }
    };
    if goal.is_some() && req.cmd != Cmd::Run && done.code == 1 {
        let of = if req.json { &mut done.out } else { &mut done.err };
        *of = once(std::mem::take(of));
    }
    // Only what is wrong is said of something that nobody asked for.
    if o.quiet && req.cmd == Cmd::Check && done.code == 0 && !req.time { done.err.clear() }
    print(1, done.out.as_bytes());
    if let (Some(binary), Some(target)) = (&done.binary, &target) {
        let made = if goal.is_some() && o.out.is_none() { target.parent().map_or(Ok(()), std::fs::create_dir_all) } else { Ok(()) };
        if let Err(e) = made.and_then(|_| write_program(target, binary)) {
            return (fail(req.json, "cannot-write", &format!("cannot write {}: {e}", target.display()), Some(&req.file)), 0);
        }
        if !req.json && !o.quiet { print(2, format!("built {}\n", target.display()).as_bytes()); }
    }
    if req.cmd == Cmd::Run && let Some(binary) = &done.binary {
        let run = exec::run_packed(req, binary);
        print(1, run.out.as_bytes());
        done.err += &run.err;
        done.code = run.code;
    }
    print(2, done.err.as_bytes());
    if req.time { print(2, format!("time: total {:.2} ms ({mode})\n", began.elapsed().as_secs_f64() * 1e3).as_bytes()); }
    (done.code, done.examples)
}

pub fn fail(json: bool, code: &str, message: &str, file: Option<&str>) -> i32 {
    print(if json { 1 } else { 2 }, report::plain(json, code, message, file).as_bytes());
    2
}

/// Write everything, or stop quietly when nobody is reading any more.
fn print(fd: i32, mut b: &[u8]) {
    while !b.is_empty() {
        match sys::write_fd(fd, b) {
            Ok(n) => b = &b[n..],
            Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
            Err(e) if e.kind() == io::ErrorKind::WouldBlock => std::thread::sleep(Duration::from_millis(1)),
            Err(_) => return,
        }
    }
}

// ------------------------------------------------------------ -o

fn output_path(o: &Options, goal: Option<&Goal>, source: &std::fs::Metadata) -> Result<PathBuf, String> {
    let p = match &o.out {
        Some(p) => p.clone(),
        None if let Some(g) = goal => return Ok(usual_output(g, o.req.release, o.req.target)),
        None => match Path::new(&o.req.file).file_stem() {
            Some(s) if o.req.target.os() == pon_ir::Os::Windows => PathBuf::from(s).with_added_extension("exe"),
            Some(s) => PathBuf::from(s),
            None => return Err("name the output with -o OUT".into()),
        },
    };
    if p.file_name().is_none() { return Err(format!("{} is not a file name", p.display())); }
    match std::fs::metadata(&p) {
        Ok(m) if m.is_dir() => Err(format!("{} is a directory; name the output with -o OUT", p.display())),
        Ok(m) if same(&p, &m, Path::new(&o.req.file), source) => Err(format!("the output {} would replace the source; use -o OUT", p.display())),
        _ => Ok(p),
    }
}

#[cfg(unix)]
fn same(_: &Path, a: &std::fs::Metadata, _: &Path, b: &std::fs::Metadata) -> bool {
    use std::os::unix::fs::MetadataExt;
    (a.dev(), a.ino()) == (b.dev(), b.ino())
}
#[cfg(windows)]
fn same(a: &Path, _: &std::fs::Metadata, b: &Path, _: &std::fs::Metadata) -> bool {
    a.canonicalize().is_ok_and(|a| b.canonicalize().is_ok_and(|b| a == b))
}

/// Write under a temporary name, then rename, so that `path` is never half
/// written and a running program is not disturbed.
fn write_program(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let mut name = std::ffi::OsString::from(".");
    name.push(path.file_name().unwrap_or_default());
    name.push(format!(".{}.tmp", std::process::id()));
    let tmp = path.with_file_name(name);
    let write = || {
        let _ = std::fs::remove_file(&tmp);
        let mut how = File::options();
        #[cfg(unix)]
        std::os::unix::fs::OpenOptionsExt::mode(&mut how, 0o777);
        let mut f = how.write(true).create_new(true).open(&tmp)?;
        f.write_all(bytes)?;
        drop(f);
        std::fs::rename(&tmp, path)
    };
    write().inspect_err(|_| { let _ = std::fs::remove_file(&tmp); })
}
