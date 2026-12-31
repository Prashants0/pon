//! Carries out one command. The background process and direct mode both come
//! through here, which is what makes their results identical.
use crate::engine::{Engine, Given, Real, Snapshot, Stats, TestInfo};
use crate::files::{Crates, Disk, Place};
use crate::report::{self, Text};
use crate::sys::{self, Queue};
use pon_ir::{CompiledFn, Diag, Platform, Program, Runtime};
use pon_link::fd::{AsRawFd, OwnedFd, RawFd};
use pon_link::{Exit, Image, Standby, StandbyPool, Stdio};
use std::fmt::Write;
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
    /// The crates that it needs, if a `Cargo.toml` says so.
    pub crates: Crates,
    /// What the program or the tests find: arguments, environment and the like, as `pon_link` wants them.
    pub process: Vec<u8>,
    /// The environment for `env!`, each variable with a NUL behind it. None until the background process asks for it.
    pub variables: Option<Vec<u8>>,
}

/// A finished command: what the caller prints, writes and exits with.
#[derive(Default, Debug)]
pub struct Done { pub out: String, pub err: String, pub binary: Option<Vec<u8>>, pub code: i32, /** In doc comments, see `examples`. */ pub examples: usize }

pub enum Step {
    /// This process cannot have all files. The one that asked may be allowed to read them, and knows better what to say.
    Leave,
    Done(Done),
    /// `main` is already launched (`pid` and `started` when launched via standby)
    /// or loaded as an `Image` ready to spawn.
    Run(ProgramRun),
    Test(TestRun),
    /// The program names a variable for `env!`, and nobody has said what is in those. Nothing was run.
    Asks,
}

pub enum LaunchKind {
    Launched { pid: i32, started: Instant },
    Image(Image),
    Client(Vec<u8>),
}

pub struct ProgramRun {
    pub kind: LaunchKind,
    times: Times,
}

/// Optional standby target passed by the daemon for `Cmd::Run`.
pub struct RunTarget<'a> {
    pub client: bool,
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
/// A panic writes its message to `report` once more.
#[cfg(windows)]
fn test_runtime(report: RawFd) -> Vec<(Runtime, CompiledFn)> { pon_codegen::runtime_reporting(report as u32) }
/// The same number in every test.
#[cfg(unix)]
fn test_runtime(_: RawFd) -> &'static [(Runtime, CompiledFn)] {
    static R: OnceLock<Vec<(Runtime, CompiledFn)>> = OnceLock::new();
    R.get_or_init(|| pon_codegen::runtime_reporting(pon_link::REPORT_FD as u32))
}

#[cfg(unix)]
fn load(p: &Program) -> Result<Image, String> { Image::load(p) }
#[cfg(unix)]
fn pack(p: &Program) -> Result<Vec<u8>, String> { Image::pack(p) }
#[cfg(windows)]
fn load(p: &Program) -> Result<Image, String> { Image::load(p, &pon_codegen::shims_for(Platform::host())) }
#[cfg(windows)]
fn pack(p: &Program) -> Result<Vec<u8>, String> { Image::pack(p, &pon_codegen::shims_for(Platform::host())) }

fn failed(req: &Request, code: &str, message: &str) -> Done {
    let text = report::plain(req.json, code, message, Some(&req.file));
    let (out, err) = if req.json { (text, String::new()) } else { (String::new(), text) };
    Done { out, err, code: 2, ..Done::default() }
}

/// Some may have written files and the like, so none is started again without being asked for.
pub fn tests_interrupted(req: &Request) -> Done {
    failed(req, "interrupted", "the background process stopped while tests were running, so there is no result; run it again")
}

pub fn execute(
    engine: &mut Engine<Real>, req: &Request, source: Vec<u8>, place: &mut Place, read_time: Duration, run_target: Option<RunTarget>,
) -> Step {
    let mut times = Times { on: req.time, text: String::new() };
    if !req.target.is_supported() {
        return Step::Done(failed(req, "unsupported", &format!("target `{}` is not implemented yet", req.target.triple())));
    }
    if pon_ir::cleanup() && req.target.arch() == pon_ir::Arch::X64 {
        return Step::Done(failed(req, "unsupported", &format!("panic cleanup for target `{}` is not implemented yet", req.target.triple())));
    }
    if source.len() > (u32::MAX / 2) as usize { return Step::Done(failed(req, "file-too-large", "the file is larger than 2 GB")); }
    let src = match String::from_utf8(source) {
        Ok(s) => s,
        Err(e) => {
            let at = e.utf8_error().valid_up_to() as u32;
            let bytes = e.into_bytes();
            let d = Diag { code: "invalid-utf8", message: format!("the file is not valid UTF-8 at byte {at}"), start: at, end: at, fix: None };
            let good = std::str::from_utf8(&bytes[..at as usize]).unwrap_or("");
            return Step::Done(errors(req, &[d], &Text::one(&req.crates.shown(&req.file).to_string(), good), times));
        }
    };
    let compile_debug = !req.release && req.cmd != Cmd::Check && !(req.cmd == Cmd::Test && engine.for_tests.is_some());
    engine.release = req.release;
    let Stats { total, redone, read_ns, scan_ns, compile_ns } = engine.update_program(src, compile_debug, place);
    times.add("read", read_time + Duration::from_nanos(read_ns));
    if place.helps && engine.shown().lacks { return Step::Leave }
    if engine.asks() { return Step::Asks }
    times.add("scan", Duration::from_nanos(scan_ns));
    times.add("compile", Duration::from_nanos(compile_ns));
    let _ = write!(times.text, " ({redone} of {total} functions)");
    // Re-check after `update_file` in case cleanup policy is activated dynamically (xk02).
    if pon_ir::cleanup() && req.target.arch() == pon_ir::Arch::X64 {
        return Step::Done(failed(req, "unsupported", &format!("panic cleanup for target `{}` is not implemented yet", req.target.triple())));
    }

    let mut diags = engine.diags();
    // Of a package only the tests are asked for: what is there without them does not count.
    let for_tests = !req.crates.is.shown.is_empty() && !req.crates.is.bare;
    let wrong = for_tests && !diags.is_empty();
    if wrong { diags.clear() }
    if matches!(req.cmd, Cmd::Run | Cmd::Build) || req.crates.is.main { diags.extend(engine.missing_main()); }
    if req.crates.is.main { for d in &mut diags { if d.code == "missing-main" { d.message = "this program has no `fn main() { .. }`".into() } } }
    if !diags.is_empty() {
        let (text, parts) = engine.source();
        return Step::Done(errors(req, &diags, &Text { names: &engine.shown().names, text, parts }, times));
    }
    if wrong || (req.cmd == Cmd::Test || for_tests) && engine.needs_another() || req.cmd == Cmd::Check && engine.is_apart() {
        let apart = engine.is_apart();
        let (engine, Stats { total, redone, scan_ns, compile_ns, .. }) = engine.for_tests(place);
        if place.helps && engine.shown().lacks { return Step::Leave }
        if engine.asks() { return Step::Asks }
        times.add("compile for tests", Duration::from_nanos(scan_ns + compile_ns));
        let _ = write!(times.text, " ({redone} of {total} functions)");
        let mut diags = engine.diags();
        if !diags.is_empty() {
            if !wrong { for d in &mut diags { d.message.push_str(if apart { " (this is so only for `test`)" } else { " (this is so only for `test`, where all code sees the traits and `impl` blocks with `#[cfg(test)]`)" }) } }
            let (text, parts) = engine.source();
            return Step::Done(errors(req, &diags, &Text { names: &engine.shown().names, text, parts }, times));
        }
        let examples = examples(engine, req);
        if req.cmd == Cmd::Check { return checked(req, total, times, examples) }
        optimize_tests(engine, req, &mut times);
        return Step::Test(TestRun::new(engine, true, req, times, examples));
    }

    if req.cmd == Cmd::Test {
        optimize_tests(engine, req, &mut times);
    } else if req.release && let Some(main) = engine.main() {
        let t = Instant::now();
        let n = engine.optimize(main);
        times.add("optimize", t.elapsed());
        let _ = write!(times.text, " ({n} functions)");
    } else if compile_debug {
        engine.ensure_debug_code();
    }
    let examples = examples(engine, req);
    let t = Instant::now();
    match req.cmd {
        Cmd::Check => checked(req, total, times, examples),
        Cmd::Test => Step::Test(TestRun::new(engine, false, req, times, examples)),
        Cmd::Build => {
            let main = engine.main().expect("`main` was checked above");
            match engine.with_program(main, req.release, runtime(req.target), |p, nums| pon_link::link(p, Some(&engine.labels(nums)), req.target, &pon_codegen::shims_for(req.target))) {
                Err(e) => Step::Done(failed(req, "link-failed", &e)),
                Ok(binary) => {
                    times.add("link", t.elapsed());
                    Step::Done(Done { err: times.finish(), binary: Some(binary), ..Done::default() })
                }
            }
        }
        Cmd::Run => {
            let main = engine.main().expect("`main` was checked above");
            let launched = engine.with_program(main, req.release, runtime(req.target), |prog, _| -> Result<_, String> {
                // A detached runner lacks the caller's controlling terminal, process
                // group, inherited descriptors and limits. Return a linked program when
                // it can start children or open files (such as `/dev/tty` or `/dev/fd/N`).
                let needs_client = |t: pon_ir::Target| matches!(
                    t,
                    pon_ir::Target::Import(pon_ir::Import::C(
                        pon_ir::CFn::Spawn | pon_ir::CFn::Open | pon_ir::CFn::Openat
                    ))
                );
                // On Windows a program is a file in any case.
                if cfg!(windows) || run_target.as_ref().is_some_and(|rt| rt.client ||
                    prog.funcs.iter().any(|f| f.code.relocs.iter().any(|r| needs_client(r.target)))) {
                    let t = Instant::now();
                    let binary = pack(prog)?;
                    return Ok((LaunchKind::Client(binary), t.elapsed()));
                }
                if let Some(rt) = run_target
                    && let (Some(pool), Some(sb)) = (rt.pool.as_mut(), rt.standby.take())
                {
                    if let Ok((pid, link_time)) = sb.launch(pool, prog, stdio(rt.io), rt.cwd, &req.process) {
                        return Ok((LaunchKind::Launched { pid, started: Instant::now() }, link_time));
                    }
                }
                let t = Instant::now();
                let mut image = load(prog)?;
                image.set_process(&req.process);
                Ok((LaunchKind::Image(image), t.elapsed()))
            });
            match launched {
                Err(e) => Step::Done(failed(req, "link-failed", &e)),
                Ok((LaunchKind::Client(binary), link_time)) => {
                    times.add("link", link_time);
                    Step::Done(Done { err: times.finish(), binary: Some(binary), ..Done::default() })
                }
                Ok((kind, link_time)) => {
                    times.add("link", link_time);
                    Step::Run(ProgramRun { kind, times })
                }
            }
        }
    }
}

/// Make the code for the tests that is still missing.
fn optimize_tests(engine: &mut Engine<Real>, req: &Request, times: &mut Times) {
    if !req.release { return engine.ensure_debug_code() }
    let t = Instant::now();
    let n = engine.optimize_tests();
    times.add("optimize", t.elapsed());
    let _ = write!(times.text, " ({n} functions)");
}

/// How many are in the doc comments of the first crate, if cargo would run them?
fn examples(engine: &Engine<Real>, req: &Request) -> usize {
    if !req.crates.is.examples { return 0 }
    let (text, parts) = engine.source();
    let names = &engine.shown().names;
    // Who asks for a file is of the same crate, and comes before it.
    let mut own = vec![true; names.len()];
    for o in &parts.crates.others { own[o.1 as usize] = false }
    for m in &parts.mods { own[m.1 as usize] = own[parts.file(m.0)] }
    (0..names.len()).filter(|n| own[*n]).map(|n| crate::examples::count(&text[parts.range(n, text)])).sum()
}
fn checked(req: &Request, total: usize, times: Times, examples: usize) -> Step {
    let err = if req.json { String::new() } else { format!("ok: {total} function{} checked\n", plural(total)) };
    Step::Done(Done { err: err + &times.finish(), examples, ..Done::default() })
}

fn errors(req: &Request, diags: &[Diag], text: &Text, times: Times) -> Done {
    let (out, err) = if req.json { (report::json(diags, text), String::new()) } else { (String::new(), report::human(diags, text)) };
    Done { out, err: err + &times.finish(), code: 1, ..Done::default() }
}

fn plural(n: usize) -> &'static str { if n == 1 { "" } else { "s" } }

fn stdio(io: [RawFd; 3]) -> Stdio { Stdio { stdin: io[0], stdout: io[1], stderr: io[2] } }
/// Start a program. `cwd` None means it starts where we are.
fn spawn(image: &Image, io: [RawFd; 3], cwd: Option<RawFd>) -> Result<i32, String> {
    let stdio = stdio(io);
    match cwd {
        Some(fd) => image.spawn_at(stdio, fd),
        None => image.spawn_local(stdio, Path::new(".")),
    }
}

pub fn run_packed(req: &Request, bytes: &[u8]) -> Done {
    let mut image = match Image::unpack(bytes) {
        Ok(image) => image,
        Err(e) => return cannot_run(req, &e),
    };
    image.set_process(&req.process);
    ProgramRun { kind: LaunchKind::Image(image), times: Times { on: req.time, text: String::new() } }.local(req)
}

impl ProgramRun {
    fn local(self, req: &Request) -> Done {
        sys::kill_kids_on_signal();
        #[cfg(windows)]
        sys::leave_keys_to_program();
        match self.start([0, 1, 2], None) {
            Err(e) => cannot_run(req, &e),
            Ok((pid, started)) => {
                sys::add_kid(pid);
                let exit = pon_link::wait(pid);
                sys::remove_kid(pid);
                self.finish(exit, started)
            }
        }
    }

    pub fn start(&self, io: [RawFd; 3], cwd: Option<RawFd>) -> Result<(i32, Instant), String> {
        match &self.kind {
            LaunchKind::Launched { pid, started } => Ok((*pid, *started)),
            LaunchKind::Client(_) => unreachable!("client launches its own binary"),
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
            Ok(Exit::Code(c)) => (c, code_text(c).map_or(String::new(), |t| format!("pon: the program ended with {t}\n"))),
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

/// Windows ends a program with the number of the exception that nobody handled. A program can also give such a number itself.
fn code_text(code: i32) -> Option<String> {
    let why = match code as u32 {
        0xC000_00FD => "which stands for a stack overflow, usually from recursion that is too deep",
        0xC000_0409 => "which `abort` gives",
        // Somebody pressed Ctrl+C.
        0xC000_013A => return None,
        0xC000_0000..0xD000_0000 => "which stands for an exception",
        _ => return None,
    };
    cfg!(windows).then(|| format!("exit code {code:#x}, {why}"))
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
    fn all(mut self) -> Vec<u8> {
        if self.dropped > 0 { return self.tail }
        self.head.append(&mut self.tail);
        self.head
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

/// The verdict on a test that ended with `exit`, and with that in its report if it panicked. With
/// `#[should_panic]`, `expected` must be in the message.
fn verdict(expected: Option<&str>, exit: Result<Exit, String>, report: Capture) -> Verdict {
    let message = report.all();
    Verdict::Failed(match (message.strip_suffix(b"\n"), exit) {
        (Some(m), _) => match expected {
            Some(e) if String::from_utf8_lossy(m).contains(e) => return Verdict::Passed,
            Some(e) => format!("panicked, but without {e:?} in the message"),
            None => "panicked".into(),
        },
        (_, Ok(Exit::Code(0))) if expected.is_none() => return Verdict::Passed,
        (_, Ok(Exit::Code(0))) => "it did not panic, as `#[should_panic]` wants".into(),
        (_, Ok(Exit::Code(c))) => code_text(c).unwrap_or_else(|| format!("exit code {c}")),
        (_, Ok(Exit::Signal(s))) => signal_text(s),
        (_, Err(e)) => format!("no result: {e}"),
    })
}

#[derive(Clone, PartialEq, Debug)]
enum Verdict { Passed, Failed(String), TimedOut, Ignored }
struct Outcome { verdict: Verdict, stdout: String, stderr: String, took: Duration }

struct Running {
    test: usize,
    pid: i32,
    /// Its stdout and stderr, and where a panic writes its message once more.
    pipes: [Option<OwnedFd>; 3],
    text: [Capture; 3],
    started: Instant,
    /// Tells when it ended, whatever we are busy with then.
    #[cfg(unix)]
    ended: Option<std::sync::mpsc::Receiver<Instant>>,
    killed: bool,
}

/// Runs tests side by side, driven by events from a `Queue`.
pub struct TestRun {
    snapshot: Snapshot,
    /// Identifies the code being tested, for `Engine::record_pass`.
    generation: u64,
    /// Did `Engine::for_tests` make it?
    pub another: bool,
    /// The names of the files.
    files: Vec<String>,
    /// What of the caller's surroundings the tests see.
    #[cfg(unix)]
    process: Vec<u8>,
    #[cfg(windows)]
    home: Option<std::sync::Arc<pon_link::Home>>,
    json: bool,
    given: Given,
    times: Times,
    /// Tests to run, in file order.
    tests: Vec<TestInfo>,
    outcomes: Vec<Option<Outcome>>,
    next: usize,
    running: Vec<Running>,
    skipped: usize,
    began: Instant,
    null: Option<OwnedFd>,
    examples: usize,
    /// For tests that fail: that of cargo in a package.
    code: i32,
}

impl TestRun {
    fn new(engine: &mut Engine<Real>, another: bool, req: &Request, times: Times, examples: usize) -> TestRun {
        let given = Given { time: req.limit, limits: pon_link::limits_of(&req.process).to_vec(), release: req.release };
        let mut tests = engine.tests(&given);
        let all = tests.len();
        tests.retain(|t| !t.cached || t.expects.ignored);
        TestRun {
            snapshot: engine.snapshot(req.release), generation: engine.generation(), another,
            files: engine.shown().names.clone(), json: req.json, given, times,
            #[cfg(unix)]
            process: req.process.clone(),
            #[cfg(windows)]
            home: pon_link::Home::new(&req.process),
            outcomes: tests.iter().map(|_| None).collect(), skipped: all - tests.len(),
            tests, next: 0, running: vec![], began: Instant::now(), null: None, examples, code: if req.crates.is.shown.is_empty() { 1 } else { 101 },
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
        if self.null.is_none() {
            self.null = Some(std::fs::File::open(if cfg!(windows) { "NUL" } else { "/dev/null" }).map_err(text)?.into());
        }
        let (out_r, out_w) = sys::new_pipe().map_err(text)?;
        let (err_r, err_w) = sys::new_pipe().map_err(text)?;
        let (report_r, report_w) = sys::new_pipe().map_err(text)?;
        let runtime = test_runtime(report_w.as_raw_fd());
        let mut image = load(&self.snapshot.program(self.tests[test].sym, &self.files, &runtime))?;
        #[cfg(unix)]
        image.set_process(&self.process);
        #[cfg(windows)]
        image.set_home(self.home.clone());
        for p in [&out_r, &err_r, &report_r] {
            sys::set_nonblocking(p);
            queue.watch_read(p.as_raw_fd()).map_err(text)?;
        }
        let limit = self.given.time.as_micros().min(u64::MAX as u128) as u64;
        sys::limit_children(limit);
        let io = stdio([self.null.as_ref().unwrap().as_raw_fd(), out_w.as_raw_fd(), err_w.as_raw_fd()]);
        let pid = image.spawn_reporting(io, report_w.as_raw_fd(), cwd, limit);
        sys::limit_children(0);
        let pid = pid.inspect_err(|_| for p in [&out_r, &err_r, &report_r] { queue.forget(p.as_raw_fd()) })?;
        sys::add_kid(pid);
        // All of the message is looked at.
        let text = [0, 0, 1 << 24].map(|keep| Capture { keep, ..Capture::default() });
        self.running.push(Running {
            test, pid, pipes: [Some(out_r), Some(err_r), Some(report_r)], text, started: Instant::now(), killed: false,
            #[cfg(unix)]
            ended: {
                let (tell, told) = std::sync::mpsc::channel();
                let wait = move || if sys::wait_for_end(pid) { let _ = tell.send(Instant::now()); };
                std::thread::Builder::new().stack_size(1 << 16).spawn(wait).ok().map(|_| told)
            },
        });
        if !queue.watch_exit(pid) { self.on_exit(pid, queue); }
        Ok(())
    }

    /// Read whatever a test printed. False when `fd` is not ours.
    pub fn on_readable(&mut self, fd: RawFd, queue: &Queue) -> bool {
        for r in &mut self.running {
            for i in 0..3 {
                if r.pipes[i].as_ref().is_some_and(|p| p.as_raw_fd() == fd) {
                    r.drain(i, queue);
                    return true;
                }
            }
        }
        false
    }

    /// Note that a process ended. False when `pid` is not ours.
    pub fn on_exit(&mut self, pid: i32, queue: &Queue) -> bool {
        let Some(i) = self.running.iter().position(|r| r.pid == pid) else { return false };
        let mut r = self.running.swap_remove(i);
        // We may be late, so its own clock says that: `pon_link::took` or `sys::limit_children`.
        #[cfg(windows)]
        let (took, late) = pon_link::took(pid).unwrap_or((r.started.elapsed(), true));
        // It may have ended by itself after its time, before the thread that waits for that came to end it.
        #[cfg(windows)]
        let too_slow = late || took > self.given.time;
        #[cfg(unix)]
        let took = r.ended.as_ref().and_then(|e| e.recv().ok()).unwrap_or_else(Instant::now) - r.started;
        let exit = pon_link::wait(pid);
        #[cfg(unix)]
        let too_slow = matches!(exit, Ok(Exit::Signal(s)) if s == sys::SIGALRM || r.killed && s == sys::SIGKILL);
        sys::remove_kid(pid);
        // Whatever it printed is in the pipes by now.
        for i in 0..3 { r.drain(i, queue) }
        r.forget(queue);
        let [stdout, stderr, report] = r.text;
        // One that ended by itself before that has a verdict of its own, even if we come late.
        let verdict = if too_slow { Verdict::TimedOut } else { verdict(self.tests[r.test].expects.panic.as_deref(), exit, report) };
        let [stdout, stderr] = [stdout, stderr].map(Capture::text);
        self.outcomes[r.test] = Some(Outcome { verdict, stdout, stderr, took });
        true
    }

    /// When `on_time` next has something to do.
    pub fn deadline(&self) -> Option<Instant> {
        if cfg!(windows) { return None }
        self.running.iter().filter(|r| !r.killed).filter_map(|r| r.started.checked_add(self.given.time)).min()
    }
    /// End tests that have run for too long. On Windows a thread for each does it.
    pub fn on_time(&mut self) {
        if cfg!(windows) { return }
        for r in &mut self.running {
            if !r.killed && r.started.elapsed() >= self.given.time {
                r.killed = true;
                sys::kill(r.pid);
            }
        }
    }
    /// Give up. Returns processes that must still be waited for.
    pub fn cancel(self, queue: &Queue) -> Vec<i32> {
        self.running.iter().map(|r| { r.forget(queue); sys::kill(r.pid); sys::remove_kid(r.pid); r.pid }).collect()
    }

    /// Have `engine`, which the tests are from, remember those that passed.
    pub fn record(&self, engine: &mut Engine<Real>) {
        for (t, o) in self.tests.iter().zip(&self.outcomes) {
            if o.as_ref().is_some_and(|o| o.verdict == Verdict::Passed) { engine.record_pass(t, self.generation, &self.given) }
        }
    }

    pub fn finish(mut self) -> Done {
        self.times.add("tests", self.began.elapsed());
        let (mut passed, mut bad, mut ignored, mut out) = (0, 0, 0, String::new());
        for (t, o) in self.tests.iter().zip(&self.outcomes) {
            let Some(o) = o else { continue };
            match o.verdict { Verdict::Passed => passed += 1, Verdict::Ignored => ignored += 1, _ => bad += 1 }
            let secs = self.given.time.as_secs_f64();
            let (status, why) = match &o.verdict {
                Verdict::Passed => ("passed", String::new()),
                Verdict::Ignored => ("ignored", String::new()),
                Verdict::Failed(why) => ("failed", why.clone()),
                Verdict::TimedOut => ("timed-out", format!("still running after {secs} s; raise the limit with --timeout SECONDS")),
            };
            if self.json {
                let _ = writeln!(out, "{{\"type\":\"test\",\"name\":{},\"status\":\"{status}\",\"reason\":{},\"file\":{},\"line\":{},\"ms\":{:.2},\"stdout\":{},\"stderr\":{}}}",
                    report::json_str(&t.name), if why.is_empty() { "null".into() } else { report::json_str(&why) },
                    report::json_str(&self.files[t.file as usize]), t.line, o.took.as_secs_f64() * 1e3,
                    report::json_str(&o.stdout), report::json_str(&o.stderr));
            } else if !matches!(o.verdict, Verdict::Passed | Verdict::Ignored) {
                let _ = writeln!(out, "FAILED {} at {}:{}: {why}", t.name, self.files[t.file as usize], t.line);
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
        Done { out, err: self.times.finish(), binary: None, code: if bad > 0 { self.code } else { 0 }, examples: self.examples }
    }
}

impl Running {
    /// Before its pipes are closed.
    fn forget(&self, queue: &Queue) { for p in self.pipes.iter().flatten() { queue.forget(p.as_raw_fd()) } }
    fn drain(&mut self, i: usize, queue: &Queue) {
        let mut buf = [0u8; 16 * 1024];
        // Bounded, so that a test printing without end cannot hold us here.
        for _ in 0..64 {
            let Some(p) = &self.pipes[i] else { return };
            match sys::read_fd(p.as_raw_fd(), &mut buf) {
                Ok(0) => { queue.forget(p.as_raw_fd()); self.pipes[i] = None }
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
    let mut place = Place { file: &req.file, base: Path::new(&req.file).parent().unwrap_or(Path::new("")).into(), files: &mut Disk::default(), made: &mut Default::default(), crates: &req.crates, helps: false };
    let stages = Real::for_platform(req.target);
    let mut engine = if req.cmd == Cmd::Check { Engine::one_shot_check(stages) } else { Engine::new(stages) };
    engine.outside.folder = Path::new(&req.file).parent().map(Path::to_path_buf);
    match execute(&mut engine, req, source, &mut place, read_time, None) {
        Step::Leave => unreachable!("only the background process leaves work to others"),
        Step::Done(d) => {
            // The process is about to exit; skip freeing thousands of IR/code Vecs.
            std::mem::forget(engine);
            d
        }
        // The variables here are those of this process.
        Step::Asks => failed(req, "internal", "nobody knows the variables of the environment"),
        Step::Run(run) => {
            let done = run.local(req);
            std::mem::forget(engine);
            done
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
                        sys::Event::Readable(fd) => { run.on_readable(fd, &queue); }
                        sys::Event::Exited(pid) => { run.on_exit(pid, &queue); }
                        // Writing and signals matter to the background process only.
                        #[cfg(unix)]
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
