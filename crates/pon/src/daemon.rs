//! The background process: one thread, one event loop. It must never have a
//! second thread while a program is being started, because that forks.
use crate::engine::{Engine, Real};
use crate::files::{Disk, Place as Stands};
use crate::exec::{self, Done, ProgramRun, Step, TestRun};
use crate::place::{self, Place};
use crate::proto;
use crate::sys::{self, Event, Queue};
use std::fs::File;
use std::io;
use std::os::fd::{AsRawFd, OwnedFd};
use std::os::unix::fs::MetadataExt;
use std::os::unix::net::UnixListener;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

const MAX_FILES: usize = 32;
const MAX_CONNECTIONS: usize = 256;
/// A single compilation that takes longer than this is a compiler bug. The
/// process is ended so that it cannot block everyone; callers then work alone.
const COMPILE_LIMIT_SECS: u32 = 60;
const HOUSEKEEPING: Duration = Duration::from_secs(60);

/// Written to stdout for the command that started us.
pub const READY: u8 = b'R';

enum Job {
    /// Waiting for the rest of the request.
    Reading,
    Program { pid: i32, run: ProgramRun, started: Instant },
    Tests { run: TestRun, cwd: OwnedFd, path: Option<PathBuf> },
    /// Everything is in `out`; close once it is sent.
    Answered,
}

struct Conn { sock: OwnedFd, input: Vec<u8>, fds: Vec<OwnedFd>, out: Vec<u8>, sent: usize, job: Job, gone: bool }

/// What is known of a program, and of its files.
struct Kept { engine: Engine<Real>, disk: Disk }
impl Default for Kept { fn default() -> Self { Kept { engine: Engine::new(Real::HOST), disk: Disk::default() } } }

struct Daemon {
    place: Place,
    socket_id: (u64, u64),
    queue: Queue,
    conns: Vec<Conn>,
    /// Most recently used last.
    files: Vec<(PathBuf, Kept)>,
    /// Killed processes that still have to be waited for.
    dying: Vec<i32>,
    pool: Option<pon_link::StandbyPool>,
    standby: Option<pon_link::Standby>,
    want_standby: bool,
    _lock: File,
}

fn file_id(p: &Path) -> Option<(u64, u64)> { std::fs::symlink_metadata(p).ok().map(|m| (m.dev(), m.ino())) }

/// Become the only background process for `place`, or None if there is one already.
fn claim(place: &Place) -> Option<File> {
    let give_up = Instant::now() + Duration::from_secs(1);
    loop {
        let f = std::fs::OpenOptions::new().create(true).truncate(false).write(true).open(place.lock()).ok()?;
        if f.try_lock().is_ok() {
            // The file may have been removed by an exiting process just before we locked it.
            let m = f.metadata().ok()?;
            if file_id(&place.lock()) == Some((m.dev(), m.ino())) { return Some(f); }
            continue;
        }
        // Somebody else holds it: fine once they answer, but they may be on their way out.
        if place.connect().is_ok() || Instant::now() > give_up { return None; }
        std::thread::sleep(Duration::from_millis(2));
    }
}

/// Entry point of the hidden `__daemon` command. Stdout is a pipe to the
/// command that started us; one byte on it means "try to connect now".
pub fn main(dir: &str, key: &str) -> i32 {
    sys::close_inherited();
    sys::new_session();
    sys::raise_fd_limit();
    for s in [sys::SIGHUP, sys::SIGINT, sys::SIGXFSZ] { sys::ignore_signal(s); }
    let _ = std::env::set_current_dir("/");
    let place = Place { dir: dir.into(), key: u64::from_str_radix(key, 16).unwrap_or(0) };
    if place::compiler_key().ok() != Some(place.key) { return 2; }
    let ready = || {
        let _ = sys::write_fd(1, &[READY]);
        sys::redirect(0, 1); // stdin is /dev/null
    };
    let Some(lock) = claim(&place) else { ready(); return 0 };
    let path = place.socket();
    let _ = std::fs::remove_file(&path);
    let Ok(listener) = place::listen(&path) else { return 2 };
    if listener.set_nonblocking(true).is_err() { return 2; }
        let (Ok(queue), Some(socket_id)) = (Queue::new(), file_id(&path)) else { return 2 };
    queue.watch_signal(sys::SIGTERM);
    if queue.watch_read(listener.as_raw_fd()).is_err() { return 2; }
    ready();
    let tmp = sys::user_temp_dir().unwrap_or_else(|| PathBuf::from("/tmp"));
    let pool = std::env::current_exe().ok().and_then(|exe| pon_link::StandbyPool::new(&exe, &tmp).ok());
    let mut d = Daemon { place, socket_id, queue, conns: vec![], files: vec![], dying: vec![], pool, standby: None, want_standby: false, _lock: lock };
    d.serve(listener);
    d.close();
    0
}

impl Daemon {
    fn serve(&mut self, listener: UnixListener) {
        let idle = std::env::var("PON_IDLE_MS").ok().and_then(|v| v.parse().ok())
            .map_or(Duration::from_secs(30 * 60), Duration::from_millis);
        let tick = HOUSEKEEPING.min(idle);
        let (mut last_used, mut last_tick) = (Instant::now(), Instant::now());
        loop {
            let deadline = self.conns.iter().filter_map(|c| match &c.job { Job::Tests { run, .. } => run.deadline(), _ => None }).min();
            let wait = deadline.map_or(tick, |d| d.saturating_duration_since(Instant::now()).min(tick));
            for ev in self.queue.wait(Some(wait)) {
                match ev {
                    Event::Signal(_) => return,
                    Event::Readable(fd) if fd == listener.as_raw_fd() => {
                        while let Ok((s, _)) = listener.accept() {
                            last_used = Instant::now();
                            self.add_conn(s.into());
                        }
                    }
                    Event::Readable(fd) => { if self.readable(fd) { return; } }
                    Event::Writable(fd) => { if let Some(c) = self.conns.iter_mut().find(|c| c.sock.as_raw_fd() == fd) { c.flush(&self.queue); } }
                    Event::Exited(pid) => self.exited(pid),
                }
            }
            self.advance_tests();
            if self.sweep() { last_used = Instant::now(); }
            if self.want_standby && self.standby.is_none() && self.conns.iter().all(|c| matches!(c.job, Job::Reading)) {
                self.want_standby = false;
                if let Some(pool) = &self.pool { self.standby = pool.prepare().ok(); }
            }
            if last_tick.elapsed() >= tick {
                last_tick = Instant::now();
                let working = self.conns.iter().any(|c| !matches!(c.job, Job::Reading));
                // Our socket was removed or replaced, or the compiler was rebuilt: nobody new will come.
                let forgotten = file_id(&self.place.socket()) != Some(self.socket_id)
                    || place::compiler_key().ok() != Some(self.place.key);
                if !working && (forgotten || last_used.elapsed() >= idle) { return; }
            }
        }
    }

    fn add_conn(&mut self, sock: OwnedFd) {
        // Refused callers do the work themselves.
        if self.conns.len() >= MAX_CONNECTIONS || !sys::peer_is_us(sock.as_raw_fd()) { return; }
        sys::set_nonblocking(&sock);
        if self.queue.watch_read(sock.as_raw_fd()).is_err() { return; }
        self.conns.push(Conn { sock, input: vec![], fds: vec![], out: vec![], sent: 0, job: Job::Reading, gone: false });
    }

    /// True when we were asked to stop.
    fn readable(&mut self, fd: i32) -> bool {
        let Some(i) = self.conns.iter().position(|c| c.sock.as_raw_fd() == fd) else {
            for c in &mut self.conns { if let Job::Tests { run, .. } = &mut c.job { if run.on_readable(fd) { break; } } }
            return false;
        };
        let c = &mut self.conns[i];
        let mut buf = [0u8; 4096];
        match sys::recv_with_fds(fd, &mut buf, &mut c.fds) {
            Ok(0) => c.gone = true,
            Ok(n) => c.input.extend_from_slice(&buf[..n]),
            Err(e) if matches!(e.kind(), io::ErrorKind::WouldBlock | io::ErrorKind::Interrupted) => return false,
            Err(_) => c.gone = true,
        }
        if c.gone { return false; }
        // Nothing more is expected after the request.
        if !matches!(c.job, Job::Reading) || c.fds.len() > proto::FDS { c.gone = true; return false; }
        if c.input.starts_with(proto::STOP) { return true; }
        let Some(len) = c.input.first_chunk::<4>().map(|l| u32::from_le_bytes(*l) as usize) else { return false };
        if len > proto::MAX_REQUEST { c.gone = true; return false; }
        if c.input.len() >= 4 + len { self.request(i); }
        false
    }

    fn request(&mut self, i: usize) {
        let c = &mut self.conns[i];
        let input = std::mem::take(&mut c.input);
        let fds: Result<[OwnedFd; proto::FDS], _> = std::mem::take(&mut c.fds).try_into();
        // Anything odd: hang up, and the caller does the work itself.
        let (Some(mut req), Ok([stdin, stdout, stderr, cwd, file])) = (proto::decode(self.place.key, &input[4..]), fds) else {
            c.gone = true;
            return;
        };
        let t = Instant::now();
        sys::alarm(COMPILE_LIMIT_SECS);
        let path = sys::fd_path(file.as_raw_fd());
        let mut source = vec![];
        if io::Read::read_to_end(&mut File::from(file), &mut source).is_err() { c.gone = true; sys::alarm(0); return; }
        let mut spare = None;
        let Kept { engine, disk } = match &path {
            Some(p) => kept_for(&mut self.files, p),
            None => spare.insert(Kept::default()),
        };
        // Nothing is there if we cannot say where the caller is, who does the work then.
        let base = sys::fd_path(cwd.as_raw_fd()).unwrap_or("/dev/null".into()).join(Path::new(&req.file).parent().unwrap_or(Path::new("")));
        let io = [stdin.as_raw_fd(), stdout.as_raw_fd(), stderr.as_raw_fd()];
        // Tests run here even if some limits of the caller cannot be had here.
        let limits = pon_link::prepare_limits(&mut req.process);
        let run_target = (req.cmd == exec::Cmd::Run).then(|| exec::RunTarget {
            client: !limits,
            pool: &mut self.pool, standby: &mut self.standby, io, cwd: cwd.as_raw_fd(),
        });
        disk.begin();
        let step = exec::execute(engine, &req, source, &mut Stands { file: &req.file, base, files: disk, helps: true }, t.elapsed(), run_target);
        disk.end();
        sys::alarm(0);

        match step {
            Step::Leave => c.gone = true,
            Step::Done(d) => c.answer(d, &self.queue),
            Step::Test(run) => {
                self.standby = None;
                self.want_standby = false;
                if !run.is_done() { proto::frame(&mut c.out, proto::TESTING, &[]); }
                c.job = Job::Tests { run, cwd, path };
                c.flush(&self.queue);
            }
            Step::Run(run) => {
                match run.start(io, Some(cwd.as_raw_fd())) {
                    Err(e) => c.answer(exec::cannot_run(&req, &e), &self.queue),
                    Ok((pid, started)) => {
                        proto::frame(&mut c.out, proto::STARTED, &pid.to_le_bytes());
                        c.flush(&self.queue);
                        c.job = Job::Program { pid, run, started };
                        if !self.queue.watch_exit(pid) { self.exited(pid); }
                    }
                }
            }
        }
    }

    fn exited(&mut self, pid: i32) {
        if let Some(i) = self.dying.iter().position(|&p| p == pid) {
            self.dying.swap_remove(i);
            let _ = pon_link::wait(pid);
            return;
        }
        for c in &mut self.conns {
            match &mut c.job {
                Job::Program { pid: p, .. } if *p == pid => {
                    let exit = pon_link::wait(pid);
                    let Job::Program { run, started, .. } = std::mem::replace(&mut c.job, Job::Answered) else { unreachable!() };
                    c.answer(run.finish(exit, started), &self.queue);
                    self.want_standby = true;
                    return;
                }
                Job::Tests { run, .. } => { if run.on_exit(pid) { return; } }
                _ => {}
            }
        }
    }

    fn advance_tests(&mut self) {
        for c in &mut self.conns {
            let Job::Tests { run, cwd, .. } = &mut c.job else { continue };
            // None starts before it is said that they do: who does not know runs them again if we end.
            if c.gone || c.sent < c.out.len() { continue; }
            run.on_time();
            run.start_more(&self.queue, Some(cwd.as_raw_fd()));
            if !run.is_done() { continue; }
            let Job::Tests { run, path, .. } = std::mem::replace(&mut c.job, Job::Answered) else { unreachable!() };
            if let Some((_, kept)) = self.files.iter_mut().find(|(p, _)| Some(p) == path.as_ref()) {
                // Each has numbers of its own. If the other one is a newer one, its generations are too.
                let engine = if run.another { kept.engine.for_tests.as_deref_mut() } else { Some(&mut kept.engine) };
                if let Some(engine) = engine { run.record(engine) }
            }
            c.answer(run.finish(), &self.queue);
        }
    }

    /// Drop finished connections. A caller who left early takes its programs along.
    fn sweep(&mut self) -> bool {
        let before = self.conns.len();
        let mut i = 0;
        while i < self.conns.len() {
            let c = &self.conns[i];
            if !c.gone && !(matches!(c.job, Job::Answered) && c.sent == c.out.len()) { i += 1; continue; }
            let job = self.conns.swap_remove(i).job;
            self.abandon(job);
        }
        self.conns.len() != before
    }

    /// Kill whatever `job` still has running.
    fn abandon(&mut self, job: Job) {
        match job {
            Job::Program { pid, .. } => { sys::kill(pid); self.dying.push(pid); }
            Job::Tests { run, .. } => self.dying.extend(run.cancel()),
            _ => {}
        }
    }

    fn close(mut self) {
        // Hang up last: that tells `pon stop` that everything here is over.
        self.standby = None;
        let jobs: Vec<_> = self.conns.iter_mut().map(|c| std::mem::replace(&mut c.job, Job::Reading)).collect();
        for job in jobs { self.abandon(job); }
        for &pid in &self.dying { let _ = pon_link::wait(pid); }
        if file_id(&self.place.socket()) == Some(self.socket_id) {
            let _ = std::fs::remove_file(self.place.socket());
            let _ = std::fs::remove_file(self.place.lock());
        }
    }
}

/// What is known of `path`, dropping the least recently used one if there are too many.
fn kept_for<'a>(files: &'a mut Vec<(PathBuf, Kept)>, path: &Path) -> &'a mut Kept {
    match files.iter().position(|(p, _)| p == path) {
        Some(i) => { let f = files.remove(i); files.push(f); }
        None => {
            if files.len() >= MAX_FILES { files.remove(0); }
            files.push((path.to_path_buf(), Kept::default()));
        }
    }
    &mut files.last_mut().unwrap().1
}

impl Conn {
    fn answer(&mut self, d: Done, queue: &Queue) {
        self.job = Job::Answered;
        for (tag, text) in [(proto::OUT, d.out.as_bytes()), (proto::ERR, d.err.as_bytes())] {
            if !text.is_empty() { proto::frame(&mut self.out, tag, text); }
        }
        if let Some(b) = &d.binary { proto::frame(&mut self.out, proto::BINARY, b); }
        proto::frame(&mut self.out, proto::EXIT, &d.code.to_le_bytes());
        self.flush(queue);
    }
    /// Send what the socket will take now; the rest goes when it has room.
    fn flush(&mut self, queue: &Queue) {
        while self.sent < self.out.len() {
            match sys::write_fd(self.sock.as_raw_fd(), &self.out[self.sent..]) {
                Ok(n) => self.sent += n,
                Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                    if queue.watch_write(self.sock.as_raw_fd()).is_err() { self.gone = true; }
                    return;
                }
                Err(_) => { self.gone = true; return; }
            }
        }
    }
}
