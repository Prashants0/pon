//! The side the user runs: hands the command to the background process, and
//! does the work itself whenever that is not possible.
use crate::exec::{self, Cmd, Request};
use crate::{background, report, sys};
use std::fs::File;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

pub struct Options { pub req: Request, pub out: Option<PathBuf>, pub no_daemon: bool }

pub fn run(o: Options, began: Instant) -> i32 {
    let req = &o.req;
    let opened = File::open(&req.file).and_then(|f| {
        let m = f.metadata()?;
        if m.is_dir() { return Err(io::ErrorKind::IsADirectory.into()); }
        Ok((f, m))
    });
    let (mut file, meta) = match opened {
        Ok(f) => f,
        Err(e) => return fail(req.json, "cannot-read", &format!("cannot read {}: {e}", req.file), Some(&req.file)),
    };
    let target = match (req.cmd, output_path(&o, &meta)) {
        (Cmd::Build, Ok(p)) => Some(p),
        (Cmd::Build, Err(e)) => return fail(req.json, "bad-output", &e, Some(&req.file)),
        _ => None,
    };

    let mut mode = "background process".to_string();
    // Pipes and the like can be read only once, and maybe slowly: do those here.
    let answer = if o.no_daemon { Err("--no-daemon".to_string()) }
        else if req.target != tovi_ir::Platform::host() { Err("cross-target".into()) }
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
                Err(e) => return fail(req.json, "cannot-read", &format!("cannot read {}: {e}", req.file), Some(&req.file)),
            };
            exec::direct(req, source, t.elapsed())
        }
    };
    print(1, done.out.as_bytes());
    if let (Some(binary), Some(target)) = (&done.binary, &target) {
        if let Err(e) = write_program(target, binary) {
            return fail(req.json, "cannot-write", &format!("cannot write {}: {e}", target.display()), Some(&req.file));
        }
        if !req.json { print(2, format!("built {}\n", target.display()).as_bytes()); }
    }
    if req.cmd == Cmd::Run && let Some(binary) = &done.binary {
        let run = exec::run_packed(req, binary);
        print(1, run.out.as_bytes());
        done.err += &run.err;
        done.code = run.code;
    }
    print(2, done.err.as_bytes());
    if req.time { print(2, format!("time: total {:.2} ms ({mode})\n", began.elapsed().as_secs_f64() * 1e3).as_bytes()); }
    done.code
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

fn output_path(o: &Options, source: &std::fs::Metadata) -> Result<PathBuf, String> {
    let p = match &o.out {
        Some(p) => p.clone(),
        None => match Path::new(&o.req.file).file_stem() {
            Some(s) if o.req.target.os() == tovi_ir::Os::Windows => PathBuf::from(s).with_added_extension("exe"),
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
