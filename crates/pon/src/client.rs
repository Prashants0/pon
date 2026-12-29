//! The side the user runs: hands the command to the background process, and
//! does the work itself whenever that is not possible.
use crate::exec::{self, Cmd, Done, Request};
use crate::place::{self, Place};
use crate::{proto, report, sys};
use std::fs::File;
use std::io::{self, Read, Write};
use std::os::fd::{AsRawFd, OwnedFd};
use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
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
        else if req.target != pon_ir::Platform::host() { Err("cross-target".into()) }
        else if !meta.is_file() { Err("not a regular file".into()) }
        else { ask(req, &file) };
    let mut done = match answer {
        Ok(d) => d,
        Err(why) => {
            mode = format!("no background process: {why}");
            let t = Instant::now();
            let mut source = vec![];
            // The background process shares our read position, and may have moved it.
            if meta.is_file() { let _ = io::Seek::rewind(&mut file); }
            if let Err(e) = file.read_to_end(&mut source) {
                return fail(req.json, "cannot-read", &format!("cannot read {}: {e}", req.file), Some(&req.file));
            }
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
            Some(s) => PathBuf::from(s),
            None => return Err("name the output with -o OUT".into()),
        },
    };
    if p.file_name().is_none() { return Err(format!("{} is not a file name", p.display())); }
    match std::fs::metadata(&p) {
        Ok(m) if m.is_dir() => Err(format!("{} is a directory; name the output with -o OUT", p.display())),
        Ok(m) if (m.dev(), m.ino()) == (source.dev(), source.ino()) => Err(format!("the output {} would replace the source; use -o OUT", p.display())),
        _ => Ok(p),
    }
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
        let mut f = File::options().write(true).create_new(true).mode(0o777).open(&tmp)?;
        f.write_all(bytes)?;
        std::fs::rename(&tmp, path)
    };
    write().inspect_err(|_| { let _ = std::fs::remove_file(&tmp); })
}

// ------------------------------------------------------------ background process

/// Have the background process do it. Err says why it could not; nothing has
/// been printed or run in that case.
fn ask(req: &Request, file: &File) -> Result<Done, String> {
    let place = Place::find()?;
    let message = proto::encode(place.key, req);
    if message.len() > proto::MAX_REQUEST { return Err("the file name is too long".into()); }
    let cwd = File::open(".").map_err(|e| format!("cannot open the current directory: {e}"))?;
    let sock = connect(&place)?;
    let fds = [0, 1, 2, cwd.as_raw_fd(), file.as_raw_fd()];
    sys::send_with_fds(sock.as_raw_fd(), &message, &fds).map_err(|e| format!("it hung up: {e}"))?;
    drop(cwd);

    let mut done = Done::default();
    let mut started = None;
    let (mut buf, mut at) = (vec![], 0);
    let mut chunk = vec![0u8; 64 * 1024];
    loop {
        while let Some((tag, body)) = proto::take_frame(&buf, &mut at) {
            let b: &[u8] = &buf[body];
            let number = || b.try_into().map(i32::from_le_bytes).unwrap_or(2);
            match tag {
                proto::OUT => done.out.push_str(&String::from_utf8_lossy(b)),
                proto::ERR => done.err.push_str(&String::from_utf8_lossy(b)),
                proto::BINARY => done.binary = Some(b.to_vec()),
                proto::STARTED => started = Some(number()),
                proto::EXIT => { done.code = number(); return Ok(done); }
                _ => {}
            }
        }
        match sys::read_fd(sock.as_raw_fd(), &mut chunk) {
            Ok(n) if n > 0 => buf.extend_from_slice(&chunk[..n]),
            Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
            _ => break,
        }
    }
    match started {
        None => Err("it stopped before answering".into()),
        // The program may have printed already, so starting over could repeat its output.
        Some(pid) => {
            sys::kill(pid);
            let err = "pon: the background process stopped while the program was running, so its output is incomplete; run it again\n";
            Ok(Done { err: err.into(), code: 2, ..Done::default() })
        }
    }
}

fn connect(place: &Place) -> Result<OwnedFd, String> {
    let e = match place.connect() {
        Ok(s) => return Ok(s),
        Err(e) => e,
    };
    if !matches!(e.kind(), io::ErrorKind::NotFound | io::ErrorKind::ConnectionRefused) { return Err(format!("cannot connect: {e}")); }
    start(place).map_err(|e| format!("cannot start it: {e}"))?;
    place.connect().map_err(|e| format!("cannot connect after starting it: {e}"))
}

/// Start the background process and wait until it, or another one, is listening.
fn start(place: &Place) -> io::Result<()> {
    let mut cmd = Command::new(std::env::current_exe()?);
    cmd.arg("__daemon").arg(&place.dir).arg(format!("{:x}", place.key)).env_clear();
    for name in ["PON_IDLE_MS", "PON_OWN_MACROS"] {
        if let Some(v) = std::env::var_os(name) { cmd.env(name, v); }
    }
    let child = cmd.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn()?;
    let pipe = OwnedFd::from(child.stdout.ok_or(io::ErrorKind::Other)?);
    let mut b = [0];
    if !sys::wait_readable(pipe.as_raw_fd(), Duration::from_secs(3)) || sys::read_fd(pipe.as_raw_fd(), &mut b)? != 1 {
        return Err(io::Error::other("it gave no sign of life"));
    }
    Ok(())
}

/// `pon stop`: end every background process of this user, whatever its version.
pub fn stop() -> i32 {
    let dir = match place::socket_dir() {
        Ok(d) => d,
        Err(e) => return fail(false, "cannot-stop", &e, None),
    };
    let mut stopped = 0;
    for entry in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
        let path = entry.path();
        if path.extension().is_none_or(|e| e != "sock") { continue; }
        let Ok(sock) = place::connect(&path) else { continue };
        let pid = sys::peer_pid(sock.as_raw_fd());
        if sys::send_with_fds(sock.as_raw_fd(), proto::STOP, &[]).is_err() { continue; }
        // It closes the connection by exiting.
        let gone = sys::wait_readable(sock.as_raw_fd(), Duration::from_secs(2));
        if !gone { if let Some(pid) = pid { sys::kill(pid); } }
        stopped += 1;
    }
    match stopped {
        0 => println!("no background process was running"),
        n => println!("stopped {n} background process{}", if n == 1 { "" } else { "es" }),
    }
    0
}
