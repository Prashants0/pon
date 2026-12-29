//! Carries out one command. The background process and direct mode both come
//! through here, which is what makes their results identical.
use crate::engine::{Engine, Real, Snapshot, Stats, TestInfo};
use crate::report;
use crate::sys::{self, Queue};
use pon_ir::{CompiledFn, Diag, Platform, Runtime};
use pon_link::{Exit, Image, Standby, StandbyPool, Stdio};
use std::fmt::Write;
use std::os::fd::{AsRawFd, OwnedFd, RawFd};
use std::path::Path;
use std::sync::OnceLock;
use std::time::{Duration, Instant};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Cmd { Check, Build, Run, Test }

#[derive(Clone, PartialEq, Debug)]
pub struct Request {
    pub cmd: Cmd,
    pub json: bool,
    pub time: bool,
    /// Optimized code with `rustc -O` behaviour; for Build and Run.
    pub release: bool,
    /// Compilation target (defaults to `Platform::host()`).
    pub target: Platform,
    /// Time limit for each test.
    pub limit: Duration,
    /// The file as the user wrote it; used in messages.
    pub file: String,
    pub process: Vec<u8>,
}

/// A finished command: what the caller prints, writes and exits with.
#[derive(Default, Debug)]
pub struct Done { pub out: String, pub err: String, pub binary: Option<Vec<u8>>, pub code: i32 }

pub enum Step {
    Done(Done),
    /// `main` is already launched (`pid` and `started` when launched via standby)
    /// or loaded as an `Image` ready to spawn.
    Run(ProgramRun),
    Test(TestRun),
}

pub enum LaunchKind {
    Launched { pid: i32, started: Instant },
    Image(Image),
}

pub struct ProgramRun {
    pub kind: LaunchKind,
    times: Times,
}

/// Optional standby target passed by the daemon for `Cmd::Run`.
pub struct RunTarget<'a> {
    pub pool: &'a mut Option<StandbyPool>,
    pub standby: &'a mut Option<Standby>,
    pub io: [RawFd; 3],
    pub cwd: RawFd,
}

struct Times { on: bool, text: String }
impl Times {
    fn add(&mut self, phase: &str, d: Duration) {
        let sep = if self.text.is_empty() { "time: " } else { ", " };
        let _ = write!(self.text, "{sep}{phase} {:.2} ms", d.as_secs_f64() * 1e3);
    }
    fn finish(self) -> String { if self.on { self.text + "\n" } else { String::new() } }
}

fn runtime(platform: Platform) -> &'static [(Runtime, CompiledFn)] {
    if platform == Platform::host() {
        static R: OnceLock<Vec<(Runtime, CompiledFn)>> = OnceLock::new();
        R.get_or_init(|| pon_codegen::runtime_for(platform))
    } else {
        // Cross-target builds run outside the daemon and exit immediately.
        Box::leak(pon_codegen::runtime_for(platform).into_boxed_slice())
    }
}

fn failed(req: &Request, code: &str, message: &str) -> Done {
    let text = report::plain(req.json, code, message, Some(&req.file));
    let (out, err) = if req.json { (text, String::new()) } else { (String::new(), text) };
    Done { out, err, code: 2, ..Done::default() }
}

pub fn execute(
    engine: &mut Engine<Real>, req: &Request, source: Vec<u8>, read_time: Duration, run_target: Option<RunTarget>,
) -> Step {
    let mut times = Times { on: req.time, text: String::new() };
    times.add("read", read_time);
    if !req.target.is_supported() {
        return Step::Done(failed(req, "unsupported", &format!("target `{}` is not implemented yet", req.target.triple())));
    }
    if source.len() > (u32::MAX / 2) as usize { return Step::Done(failed(req, "file-too-large", "the file is larger than 2 GB")); }
    let src = match String::from_utf8(source) {
        Ok(s) => s,
        Err(e) => {
            let at = e.utf8_error().valid_up_to() as u32;
            let bytes = e.into_bytes();
            let d = Diag { code: "invalid-utf8", message: format!("the file is not valid UTF-8 at byte {at}"), start: at, end: at, fix: None };
            let good = std::str::from_utf8(&bytes[..at as usize]).unwrap_or("");
            return Step::Done(errors(req, &[d], good, times));
        }
    };
    let compile_debug = !req.release && req.cmd != Cmd::Check;
    let Stats { total, redone, scan_ns, compile_ns } = engine.update_file(src, compile_debug, &req.file);
    times.add("scan", Duration::from_nanos(scan_ns));
    times.add("compile", Duration::from_nanos(compile_ns));
    let _ = write!(times.text, " ({redone} of {total} functions)");

    let mut diags = engine.diags();
    if matches!(req.cmd, Cmd::Run | Cmd::Build) { diags.extend(engine.missing_main()); }
    if !diags.is_empty() {
        let src = engine.source();
        return Step::Done(errors(req, &diags, src, times));
    }

    if req.release && let Some(main) = engine.main() {
        let t = Instant::now();
        let n = engine.optimize(main);
        times.add("optimize", t.elapsed());
        let _ = write!(times.text, " ({n} functions)");
    } else if compile_debug {
        engine.ensure_debug_code();
    }
    let t = Instant::now();
    match req.cmd {
        Cmd::Check => {
            let err = if req.json { String::new() } else { format!("ok: {total} function{} checked\n", plural(total)) };
            Step::Done(Done { err: err + &times.finish(), ..Done::default() })
        }
        Cmd::Test => Step::Test(TestRun::new(engine, req, times)),
        Cmd::Build => {
            let main = engine.main().expect("`main` was checked above");
            match engine.with_program(main, req.release, &req.file, runtime(req.target), |p, nums| pon_link::link(p, Some(&engine.labels(nums)), req.target)) {
                Err(e) => Step::Done(failed(req, "link-failed", &e)),
                Ok(binary) => {
                    times.add("link", t.elapsed());
                    Step::Done(Done { err: times.finish(), binary: Some(binary), ..Done::default() })
                }
            }
        }
        Cmd::Run => {
            let main = engine.main().expect("`main` was checked above");
            let launched = engine.with_program(main, req.release, &req.file, runtime(req.target), |prog, _| -> Result<_, String> {
                if let Some(rt) = run_target
                    && let (Some(pool), Some(sb)) = (rt.pool.as_mut(), rt.standby.take())
                {
                    let stdio = Stdio { stdin: rt.io[0], stdout: rt.io[1], stderr: rt.io[2] };
                    if let Ok((pid, link_time)) = sb.launch(pool, prog, stdio, rt.cwd, &req.process) {
                        return Ok((LaunchKind::Launched { pid, started: Instant::now() }, link_time));
                    }
                }
                let t = Instant::now();
                let mut image = Image::load(prog)?;
                image.set_process(&req.process);
                Ok((LaunchKind::Image(image), t.elapsed()))
            });
            match launched {
                Err(e) => Step::Done(failed(req, "link-failed", &e)),
                Ok((kind, link_time)) => {
                    times.add("link", link_time);
                    Step::Run(ProgramRun { kind, times })
                }
            }
        }
    }
}

fn errors(req: &Request, diags: &[Diag], src: &str, times: Times) -> Done {
    let (out, err) = if req.json { (report::json(diags, &req.file, src), String::new()) }
        else { (String::new(), report::human(diags, &req.file, src)) };
    Done { out, err: err + &times.finish(), binary: None, code: 1 }
}

fn plural(n: usize) -> &'static str { if n == 1 { "" } else { "s" } }

/// Start a program. `cwd` None means it starts where we are.
fn spawn(image: &Image, io: [RawFd; 3], cwd: Option<RawFd>) -> Result<i32, String> {
    let stdio = Stdio { stdin: io[0], stdout: io[1], stderr: io[2] };
    match cwd {
        Some(fd) => image.spawn_at(stdio, fd),
        None => image.spawn(stdio, Path::new(".")),
    }
}

impl ProgramRun {
    pub fn start(&self, io: [RawFd; 3], cwd: Option<RawFd>) -> Result<(i32, Instant), String> {
        match &self.kind {
            LaunchKind::Launched { pid, started } => Ok((*pid, *started)),
            LaunchKind::Image(image) => {
                let started = Instant::now();
                let pid = spawn(image, io, cwd)?;
                Ok((pid, started))
            }
        }
    }

    pub fn finish(mut self, exit: Result<Exit, String>, started: Instant) -> Done {
        self.times.add("run", started.elapsed());
        let (code, mut err) = match exit {
            Ok(Exit::Code(c)) => (c, String::new()),
            Ok(Exit::Signal(s)) => (128 + s, format!("pon: {}\n", signal_text(s))),
            Err(e) => (2, format!("pon: cannot get the program's result: {e}\n")),
        };
        err += &self.times.finish();
        Done { err, code, ..Done::default() }
    }
}

fn signal_text(s: i32) -> String {
    let why = if s == 10 || s == 11 { ", usually a stack overflow from recursion that is too deep" } else { "" };
    format!("the program was killed by signal {s}{why}")
}

// ------------------------------------------------------------ tests

/// The first part and the last part of a stream that may be endless.
#[derive(Default)]
struct Capture { head: Vec<u8>, tail: Vec<u8>, dropped: usize, /** How much of the end is kept until the program is done, if not `TAIL`. */ keep: usize }
const HEAD: usize = 8 * 1024;
const TAIL: usize = 8 * 1024;
impl Capture {
    fn push(&mut self, mut b: &[u8]) {
        let n = b.len().min(HEAD - self.head.len());
        self.head.extend_from_slice(&b[..n]);
        b = &b[n..];
        self.tail.extend_from_slice(b);
        let keep = self.keep.max(TAIL);
        if self.tail.len() > 2 * keep { self.trim(keep); }
    }
    fn trim(&mut self, keep: usize) {
        let extra = self.tail.len().saturating_sub(keep);
        self.tail.drain(..extra);
        self.dropped += extra;
    }
    fn text(mut self) -> String {
        if self.dropped == 0 && self.tail.len() <= TAIL {
            self.head.append(&mut self.tail);
            return String::from_utf8_lossy(&self.head).into_owned();
        }
        self.trim(TAIL);
        format!("{}\n[... {} bytes left out ...]\n{}", String::from_utf8_lossy(&self.head), self.dropped, String::from_utf8_lossy(&self.tail))
    }
}

/// The message of a panic: what stands after the last `panicked at FILE:LINE:COLUMN:` in what a program that ended
/// so has printed. None if there is no such line, which means that it left by itself.
fn message(c: &Capture) -> Option<String> {
    let all = if c.dropped == 0 { [&c.head[..], &c.tail[..]].concat() } else { c.tail.clone() };
    let all = String::from_utf8_lossy(&all);
    let place = |l: &str| l.strip_prefix("panicked at ").and_then(|l| l.strip_suffix(':')).is_some_and(|l| l.rsplit(':').take(2).all(|n| !n.is_empty() && n.bytes().all(|c| c.is_ascii_digit())));
    let mut end = all.len();
    while end > 0 {
        let start = all[..end].rfind('\n').map_or(0, |i| i + 1);
        if place(&all[start..end]) { return Some(all.get(end + 1..).map_or("", |m| m.strip_suffix('\n').unwrap_or(m)).into()) }
        end = start.saturating_sub(1);
    }
    None
}
/// The verdict on a test with `#[should_panic]` that ended with `exit`.
fn after_panic(expected: &str, exit: &Result<Exit, String>, stderr: &Capture) -> Option<Verdict> {
    match exit {
        Ok(Exit::Code(0)) => Some(Verdict::Failed("it did not panic, as `#[should_panic]` wants".into())),
        Ok(Exit::Code(101)) => Some(match message(stderr)? {
            m if m.contains(expected) => Verdict::Passed,
            _ => Verdict::Failed(format!("panicked, but without {expected:?} in the message")),
        }),
        _ => None,
    }
}

#[derive(Clone, PartialEq, Debug)]
enum Verdict { Passed, Failed(String), TimedOut, Ignored }
struct Outcome { verdict: Verdict, stdout: String, stderr: String, took: Duration }

struct Running {
    test: usize,
    pid: i32,
    pipes: [Option<OwnedFd>; 2],
    text: [Capture; 2],
    started: Instant,
    killed: bool,
    exit: Option<Result<Exit, String>>,
}

/// Runs tests side by side, driven by events from a `Queue`.
pub struct TestRun {
    snapshot: Snapshot,
    /// Identifies the code being tested, for `Engine::record_pass`.
    pub generation: u64,
    file: String,
    json: bool,
    limit: Duration,
    times: Times,
    /// Tests to run, in file order.
    tests: Vec<TestInfo>,
    outcomes: Vec<Option<Outcome>>,
    next: usize,
    running: Vec<Running>,
    skipped: usize,
    began: Instant,
    null: Option<OwnedFd>,
}

impl TestRun {
    fn new(engine: &mut Engine<Real>, req: &Request, times: Times) -> TestRun {
        let mut tests = engine.tests();
        let all = tests.len();
        tests.retain(|t| !t.cached || t.expects.ignored);
        TestRun {
            snapshot: engine.snapshot(false), generation: engine.generation(),
            file: req.file.clone(), json: req.json, limit: req.limit, times,
            outcomes: tests.iter().map(|_| None).collect(), skipped: all - tests.len(),
            tests, next: 0, running: vec![], began: Instant::now(), null: None,
        }
    }

    pub fn is_done(&self) -> bool { self.next == self.tests.len() && self.running.is_empty() }

    /// Start as many tests as there is room for.
    pub fn start_more(&mut self, queue: &Queue, cwd: Option<RawFd>) {
        static CORES: OnceLock<usize> = OnceLock::new();
        let room = *CORES.get_or_init(|| std::thread::available_parallelism().map_or(1, |n| n.get()).min(32));
        while self.next < self.tests.len() && self.running.len() < room {
            let test = self.next;
            self.next += 1;
            if self.tests[test].expects.ignored {
                self.outcomes[test] = Some(Outcome { verdict: Verdict::Ignored, stdout: String::new(), stderr: String::new(), took: Duration::ZERO });
                continue;
            }
            if let Err(e) = self.start(test, queue, cwd) {
                self.outcomes[test] = Some(Outcome {
                    verdict: Verdict::Failed(format!("could not start: {e}")), stdout: String::new(), stderr: String::new(), took: Duration::ZERO,
                });
            }
        }
    }

    fn start(&mut self, test: usize, queue: &Queue, cwd: Option<RawFd>) -> Result<(), String> {
        let text = |e: std::io::Error| e.to_string();
        let image = Image::load(&self.snapshot.program(self.tests[test].sym, &self.file, runtime(Platform::host())))?;
        if self.null.is_none() {
            self.null = Some(std::fs::File::open("/dev/null").map_err(text)?.into());
        }
        let (out_r, out_w) = sys::new_pipe().map_err(text)?;
        let (err_r, err_w) = sys::new_pipe().map_err(text)?;
        for p in [&out_r, &err_r] {
            sys::set_nonblocking(p);
            queue.watch_read(p.as_raw_fd()).map_err(text)?;
        }
        // A second line of defence if we are killed while the test hangs.
        let backstop = self.limit.as_secs().saturating_add(3).min(u32::MAX as u64) as u32;
        sys::limit_children(backstop);
        let pid = spawn(&image, [self.null.as_ref().unwrap().as_raw_fd(), out_w.as_raw_fd(), err_w.as_raw_fd()], cwd);
        sys::limit_children(0);
        let pid = pid?;
        sys::add_kid(pid);
        let mut text: [Capture; 2] = Default::default();
        // All of the message is looked at.
        if self.tests[test].expects.panic.is_some() { text[1].keep = 1 << 24 }
        self.running.push(Running {
            test, pid, pipes: [Some(out_r), Some(err_r)], text, started: Instant::now(), killed: false, exit: None,
        });
        if !queue.watch_exit(pid) { self.on_exit(pid); }
        Ok(())
    }

    /// Read whatever a test printed. False when `fd` is not ours.
    pub fn on_readable(&mut self, fd: RawFd) -> bool {
        for r in &mut self.running {
            for i in 0..2 {
                if r.pipes[i].as_ref().is_some_and(|p| p.as_raw_fd() == fd) {
                    r.drain(i);
                    return true;
                }
            }
        }
        false
    }

    /// Note that a process ended. False when `pid` is not ours.
    pub fn on_exit(&mut self, pid: i32) -> bool {
        let Some(i) = self.running.iter().position(|r| r.pid == pid) else { return false };
        let mut r = self.running.swap_remove(i);
        r.exit = Some(pon_link::wait(pid));
        sys::remove_kid(pid);
        // Whatever it printed is in the pipes by now.
        r.drain(0);
        r.drain(1);
        let exit = r.exit.take().unwrap();
        let expected = self.tests[r.test].expects.panic.as_deref().filter(|_| !r.killed);
        let verdict = match exit {
            _ if let Some(v) = expected.and_then(|e| after_panic(e, &exit, &r.text[1])) => v,
            Ok(Exit::Code(0)) => Verdict::Passed,
            _ if r.killed => Verdict::TimedOut,
            Ok(Exit::Code(101)) if expected.is_some() => Verdict::Failed("exit code 101 without a panic".into()),
            Ok(Exit::Code(101)) => Verdict::Failed("panicked".into()),
            Ok(Exit::Code(c)) => Verdict::Failed(format!("exit code {c}")),
            Ok(Exit::Signal(s)) => Verdict::Failed(signal_text(s)),
            Err(e) => Verdict::Failed(format!("no result: {e}")),
        };
        let [stdout, stderr] = r.text.map(Capture::text);
        self.outcomes[r.test] = Some(Outcome { verdict, stdout, stderr, took: r.started.elapsed() });
        true
    }

    /// When `on_time` next has something to do.
    pub fn deadline(&self) -> Option<Instant> {
        self.running.iter().filter(|r| !r.killed).filter_map(|r| r.started.checked_add(self.limit)).min()
    }
    /// End tests that have run for too long.
    pub fn on_time(&mut self) {
        for r in &mut self.running {
            if !r.killed && r.started.elapsed() >= self.limit {
                r.killed = true;
                sys::kill(r.pid);
            }
        }
    }
    /// Give up. Returns processes that must still be waited for.
    pub fn cancel(self) -> Vec<i32> {
        self.running.iter().map(|r| { sys::kill(r.pid); sys::remove_kid(r.pid); r.pid }).collect()
    }

    /// Tests that passed, for `Engine::record_pass`.
    pub fn passed(&self) -> impl Iterator<Item = pon_ir::SymId> + '_ {
        self.tests.iter().zip(&self.outcomes).filter(|(_, o)| o.as_ref().is_some_and(|o| o.verdict == Verdict::Passed)).map(|(t, _)| t.sym)
    }

    pub fn finish(mut self) -> Done {
        self.times.add("tests", self.began.elapsed());
        let (mut passed, mut bad, mut ignored, mut out) = (0, 0, 0, String::new());
        for (t, o) in self.tests.iter().zip(&self.outcomes) {
            let Some(o) = o else { continue };
            match o.verdict { Verdict::Passed => passed += 1, Verdict::Ignored => ignored += 1, _ => bad += 1 }
            let secs = self.limit.as_secs_f64();
            let (status, why) = match &o.verdict {
                Verdict::Passed => ("passed", String::new()),
                Verdict::Ignored => ("ignored", String::new()),
                Verdict::Failed(why) => ("failed", why.clone()),
                Verdict::TimedOut => ("timed-out", format!("still running after {secs} s; raise the limit with --timeout SECONDS")),
            };
            if self.json {
                let _ = writeln!(out, "{{\"type\":\"test\",\"name\":{},\"status\":\"{status}\",\"reason\":{},\"file\":{},\"line\":{},\"ms\":{:.2},\"stdout\":{},\"stderr\":{}}}",
                    report::json_str(&t.name), if why.is_empty() { "null".into() } else { report::json_str(&why) },
                    report::json_str(&self.file), t.line, o.took.as_secs_f64() * 1e3,
                    report::json_str(&o.stdout), report::json_str(&o.stderr));
            } else if !matches!(o.verdict, Verdict::Passed | Verdict::Ignored) {
                let _ = writeln!(out, "FAILED {} at {}:{}: {why}", t.name, self.file, t.line);
                for (name, text) in [("stderr", &o.stderr), ("stdout", &o.stdout)] {
                    if text.is_empty() { continue; }
                    let _ = writeln!(out, "  {name}:");
                    for l in text.lines() { let _ = writeln!(out, "    {l}"); }
                }
            }
        }
        let skipped = self.skipped;
        if self.json {
            let _ = writeln!(out, "{{\"type\":\"summary\",\"passed\":{passed},\"failed\":{bad},\"skipped\":{skipped},\"ignored\":{ignored}}}");
        } else {
            let verdict = if bad == 0 { "ok" } else { "FAILED" };
            let _ = write!(out, "{verdict}: {passed} passed, {bad} failed");
            if ignored > 0 { let _ = write!(out, ", {ignored} ignored"); }
            if skipped > 0 { let _ = write!(out, ", {skipped} skipped (passed before, nothing they use changed)"); }
            out.push('\n');
        }
        Done { out, err: self.times.finish(), binary: None, code: (bad > 0) as i32 }
    }
}

impl Running {
    fn drain(&mut self, i: usize) {
        let mut buf = [0u8; 16 * 1024];
        // Bounded, so that a test printing without end cannot hold us here.
        for _ in 0..64 {
            let Some(p) = &self.pipes[i] else { return };
            match sys::read_fd(p.as_raw_fd(), &mut buf) {
                Ok(0) => self.pipes[i] = None,
                Ok(n) => self.text[i].push(&buf[..n]),
                Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
                Err(_) => return,
            }
        }
    }
}

// ------------------------------------------------------------ direct mode

/// Do everything in this process, without the background process.
pub fn direct(req: &Request, source: Vec<u8>, read_time: Duration) -> Done {
    let mut engine = Engine::new(Real::for_platform(req.target));
    match execute(&mut engine, req, source, read_time, None) {
        Step::Done(d) => {
            // The process is about to exit; skip freeing thousands of IR/code Vecs.
            std::mem::forget(engine);
            d
        }
        Step::Run(run) => {
            sys::kill_kids_on_signal();
            match run.start([0, 1, 2], None) {
                Err(e) => failed(req, "cannot-run", &e),
                Ok((pid, started)) => {
                    sys::add_kid(pid);
                    let exit = pon_link::wait(pid);
                    sys::remove_kid(pid);
                    let done = run.finish(exit, started);
                    std::mem::forget(engine);
                    done
                }
            }
        }
        Step::Test(mut run) => {
            sys::kill_kids_on_signal();
            let queue = match Queue::new() {
                Ok(q) => q,
                Err(e) => return failed(req, "cannot-run", &e.to_string()),
            };
            loop {
                run.start_more(&queue, None);
                if run.is_done() { return run.finish(); }
                let limit = run.deadline().map(|d| d.saturating_duration_since(Instant::now()));
                for ev in queue.wait(limit) {
                    match ev {
                        sys::Event::Readable(fd) => { run.on_readable(fd); }
                        sys::Event::Exited(pid) => { run.on_exit(pid); }
                        _ => {}
                    }
                }
                run.on_time();
            }
        }
    }
}

pub fn cannot_run(req: &Request, why: &str) -> Done { failed(req, "cannot-run", why) }

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn capture_keeps_both_ends() {
        let mut c = Capture::default();
        c.push(b"start ");
        for _ in 0..1000 { c.push(&[b'x'; 1000]); }
        c.push(b" end");
        assert!(c.head.len() + c.tail.len() < 40_000);
        let t = c.text();
        assert!(t.starts_with("start x") && t.ends_with("x end") && t.contains(&format!("{} bytes left out", 1_000_010 - HEAD - TAIL)));
        let mut c = Capture::default();
        c.push(&[b'a'; HEAD + 5]);
        assert_eq!(c.text(), "a".repeat(HEAD + 5));
    }
}
