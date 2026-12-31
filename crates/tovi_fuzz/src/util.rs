//! Random numbers, running programs with a time limit, and a small worker pool.
use std::fs::{self, File};
use std::io::Write;
use std::os::unix::process::{CommandExt, ExitStatusExt};
use std::path::{Path, PathBuf};
use std::process::{ChildStdin, Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

unsafe extern "C" {
    fn kill(pid: i32, sig: i32) -> i32;
    #[cfg(target_os = "macos")]
    fn proc_pid_rusage(pid: i32, kind: i32, out: *mut u64) -> i32;
}

/// splitmix64: tiny, and every seed gives a good stream.
#[derive(Clone)]
pub struct Rng(u64);

impl Rng {
    pub fn new(seed: u64) -> Rng {
        let mut r = Rng(seed ^ 0x9E37_79B9_7F4A_7C15);
        r.next();
        r
    }
    pub fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }
    pub fn below(&mut self, n: usize) -> usize {
        (self.next() % n.max(1) as u64) as usize
    }
    /// True `pct` times out of 100.
    pub fn chance(&mut self, pct: usize) -> bool {
        self.below(100) < pct
    }
    pub fn pick<'a, T>(&mut self, items: &'a [T]) -> &'a T {
        &items[self.below(items.len())]
    }
    /// An index chosen with the given weights.
    pub fn weighted(&mut self, w: &[usize]) -> usize {
        let mut n = self.below(w.iter().sum());
        for (i, &x) in w.iter().enumerate() {
            if n < x {
                return i;
            }
            n -= x;
        }
        0
    }
    pub fn shuffle<T>(&mut self, v: &mut [T]) {
        for i in (1..v.len()).rev() {
            v.swap(i, self.below(i + 1));
        }
    }
}

/// What a finished (or killed) program did.
#[derive(Clone, Debug, Default)]
pub struct Out {
    pub code: Option<i32>,
    pub signal: Option<i32>,
    pub timed_out: bool,
    pub stdout: Vec<u8>,
    pub stderr: Vec<u8>,
    pub secs: f64,
    /// What `Tools::watched` found.
    pub memory: Option<String>,
}

impl Out {
    pub fn ok(&self) -> bool {
        self.code == Some(0)
    }
    /// "exit 101", "signal 11" or "timeout".
    pub fn status(&self) -> String {
        match (self.timed_out, self.code, self.signal) {
            (true, ..) => "timeout".into(),
            (_, Some(c), _) => format!("exit {c}"),
            (_, _, Some(s)) => format!("signal {s}"),
            _ => "unknown".into(),
        }
    }
    pub fn err_text(&self) -> String {
        String::from_utf8_lossy(&self.stderr).into_owned()
    }
    pub fn out_text(&self) -> String {
        String::from_utf8_lossy(&self.stdout).into_owned()
    }
}

static COUNTER: AtomicU64 = AtomicU64::new(0);
pub fn unique() -> u64 {
    COUNTER.fetch_add(1, Ordering::Relaxed)
}

const MAX_OUTPUT: u64 = 64 << 20;
/// A program gone wild must not take the whole computer with it.
const MAX_MEMORY: u64 = 3 << 30;

/// Bytes of memory a process uses.
fn memory(pid: i32) -> u64 {
    #[cfg(target_os = "macos")]
    {
        // `rusage_info_v0`: 16 bytes of id, then 64-bit fields, of which the eighth is `ri_phys_footprint`.
        let mut info = [0u64; 64];
        if unsafe { proc_pid_rusage(pid, 0, info.as_mut_ptr()) } == 0 { info[2 + 7] } else { 0 }
    }
    #[cfg(target_os = "linux")]
    {
        let Ok(s) = fs::read_to_string(format!("/proc/{pid}/statm")) else { return 0 };
        let pages: u64 = s.split_whitespace().nth(1).and_then(|v| v.parse().ok()).unwrap_or(0);
        pages.saturating_mul(4096)
    }
}

/// Knows every program that runs now, and ends them when this process is gone, however it ended.
/// Generated programs may be endless, and `kill -9` leaves no time to clean up here.
static GUARDIAN: Mutex<Option<ChildStdin>> = Mutex::new(None);

/// Tell the guardian something, starting it if need be.
fn tell(to: &mut Option<ChildStdin>, what: std::fmt::Arguments) {
    let to = to.get_or_insert_with(|| {
        let me = std::env::current_exe().unwrap_or_else(|e| die(&format!("cannot find this program: {e}")));
        // In a group of its own, since the whole group of this process may be ended at once.
        let c = Command::new(me).arg("__guardian").stdin(Stdio::piped()).stdout(Stdio::null()).stderr(Stdio::null()).process_group(0).spawn();
        c.ok().and_then(|c| c.stdin).unwrap_or_else(|| die("cannot start the process that cleans up"))
    });
    let _ = to.write_fmt(what);
}
/// All went well: nothing runs any more.
pub fn dismiss() {
    if let Some(mut to) = GUARDIAN.lock().unwrap().take() {
        let _ = to.write_all(b"done\n");
    }
}
/// The guardian itself. Its input ends with the process that started it.
pub fn guardian() {
    let (mut running, mut tovi) = (vec![], None);
    for line in std::io::stdin().lines().map_while(Result::ok) {
        match line.split_once(' ') {
            Some(("start", pid)) => running.extend(pid.parse::<i32>()),
            Some(("end", pid)) => running.retain(|p| pid.parse() != Ok(*p)),
            Some(("serves", path)) => tovi = Some(path.to_string()),
            _ => return,
        }
    }
    for pid in running {
        unsafe { kill(-pid, 9) };
    }
    // Its background process may still be there.
    if let Some(mut c) = tovi.and_then(|p| Command::new(p).arg("stop").process_group(0).spawn().ok()) {
        let start = Instant::now();
        while matches!(c.try_wait(), Ok(None)) && start.elapsed() < Duration::from_secs(5) {
            std::thread::sleep(Duration::from_millis(10));
        }
        unsafe { kill(-(c.id() as i32), 9) };
    }
}

/// Run to completion. Output goes through files, not pipes: a background process
/// that keeps our pipe open would otherwise make us wait for it forever.
pub fn run(cmd: &mut Command, timeout: Duration, tmp: &Path) -> Out {
    let id = format!("{}_{}", std::process::id(), unique());
    let (po, pe) = (tmp.join(format!("o{id}")), tmp.join(format!("e{id}")));
    let make = |p: &Path| File::create(p).unwrap_or_else(|e| die(&format!("cannot create {}: {e}", p.display())));
    cmd.stdin(Stdio::null()).stdout(make(&po)).stderr(make(&pe)).process_group(0);
    let start = Instant::now();
    let mut child = match cmd.spawn() {
        Ok(c) => c,
        Err(e) => die(&format!("cannot start {:?}: {e}", cmd.get_program())),
    };
    let pid = child.id() as i32;
    tell(&mut GUARDIAN.lock().unwrap(), format_args!("start {pid}\n"));
    // (finished, killed)
    let state = Arc::new((Mutex::new((false, false)), Condvar::new()));
    let dog = {
        let (state, po) = (state.clone(), po.clone());
        std::thread::spawn(move || {
            let mut g = state.0.lock().unwrap();
            while !g.0 {
                g = state.1.wait_timeout(g, Duration::from_millis(100)).unwrap().0;
                let big = fs::metadata(&po).is_ok_and(|m| m.len() > MAX_OUTPUT);
                if !g.0 && (start.elapsed() > timeout || big || memory(pid) > MAX_MEMORY) {
                    g.1 = true;
                    unsafe { kill(-pid, 9) };
                    return;
                }
            }
        })
    };
    let status = child.wait().expect("wait");
    let secs = start.elapsed().as_secs_f64();
    // What it started itself, if that is still there.
    unsafe { kill(-pid, 9) };
    tell(&mut GUARDIAN.lock().unwrap(), format_args!("end {pid}\n"));
    state.0.lock().unwrap().0 = true;
    state.1.notify_all();
    dog.join().unwrap();
    let timed_out = state.0.lock().unwrap().1;
    let out = Out {
        code: status.code(),
        signal: status.signal(),
        timed_out,
        stdout: fs::read(&po).unwrap_or_default(),
        stderr: fs::read(&pe).unwrap_or_default(),
        secs,
        memory: None,
    };
    let _ = fs::remove_file(&po);
    let _ = fs::remove_file(&pe);
    out
}

pub fn die(msg: &str) -> ! {
    eprintln!("tovi_fuzz: {msg}");
    std::process::exit(2)
}

pub fn write(p: &Path, text: impl AsRef<[u8]>) {
    if let Some(d) = p.parent() {
        let _ = fs::create_dir_all(d);
    }
    fs::write(p, text).unwrap_or_else(|e| die(&format!("cannot write {}: {e}", p.display())));
}

/// A program: the text of its first file, and path and text of the others.
pub type Program = (String, Vec<(String, String)>);
/// Write a program into the folder of `main`, in which nothing else stays.
pub fn write_program(main: &Path, (root, files): &Program) {
    let folder = main.parent().unwrap();
    let mut old = vec![folder.to_path_buf()];
    while let Some(d) = old.pop() {
        for e in fs::read_dir(d).into_iter().flatten().flatten().map(|e| e.path()) {
            if e.is_dir() { old.push(e) } else if e != main && !files.iter().any(|f| folder.join(&f.0) == e) { let _ = fs::remove_file(e); }
        }
    }
    for (path, text) in files { write(&folder.join(path), text) }
    write(main, root);
}

/// Call `f(0..n)` from `jobs` threads. `f` returns false to stop everything early.
pub fn parallel(n: usize, jobs: usize, f: impl Fn(usize) -> bool + Sync) {
    let next = AtomicU64::new(0);
    std::thread::scope(|s| {
        for _ in 0..jobs.max(1) {
            // The interpreter and shrinker recurse deeply; stack pages are only used on demand.
            std::thread::Builder::new()
                .stack_size(256 << 20)
                .spawn_scoped(s, || {
                    loop {
                        let i = next.fetch_add(1, Ordering::Relaxed);
                        if i >= n as u64 {
                            return;
                        }
                        if !f(i as usize) {
                            next.store(n as u64, Ordering::Relaxed);
                        }
                    }
                })
                .expect("thread");
        }
    });
}

/// The compiler under test, plus rustc, the judge.
#[derive(Clone)]
pub struct Tools {
    pub tovi: PathBuf,
    pub rustc: PathBuf,
    pub work: PathBuf,
    pub failures: PathBuf,
    /// Compare `tovi --release` with `rustc -O`: overflow wraps on both sides.
    pub release: bool,
    /// The library that watches memory, and the blocks a program owns that never asked for any.
    pub guard: Option<(PathBuf, u64)>,
}

/// Lints rustc turns into errors that Tovi may instead leave to run time.
pub const JUDGE: [&str; 5] = ["--edition=2024", "-Awarnings", "-Aarithmetic_overflow", "-Aunconditional_panic", "-Cdebuginfo=0"];

impl Tools {
    pub fn new(tovi: PathBuf, work: PathBuf) -> Tools {
        let failures = work.join("failures");
        for d in [work.join("tmp"), failures.clone()] {
            fs::create_dir_all(&d).unwrap_or_else(|e| die(&format!("cannot create {}: {e}", d.display())));
        }
        // Skip the rustup launcher: it adds start-up time to every rustc run.
        let real = Command::new("rustc").args(["--print", "sysroot"]).output().ok();
        let rustc = real
            .and_then(|o| String::from_utf8(o.stdout).ok())
            .map(|s| Path::new(s.trim()).join("bin/rustc"))
            .filter(|p| p.exists())
            .unwrap_or_else(|| "rustc".into());
        Tools { tovi, rustc, work, failures, release: false, guard: None }
    }
    pub fn tmp(&self) -> PathBuf {
        self.work.join("tmp")
    }
    /// A fresh path in the temporary folder.
    pub fn fresh(&self, ext: &str) -> PathBuf {
        self.tmp().join(format!("p{}_{}.{ext}", std::process::id(), unique()))
    }
    pub fn exec(&self, cmd: &mut Command, secs: u64) -> Out {
        run(cmd, Duration::from_secs(secs), &self.tmp())
    }
    pub fn tovi(&self, args: &[&str], file: &Path, secs: u64) -> Out {
        let release = self.release && matches!(args[0], "run" | "build");
        self.exec(Command::new(&self.tovi).arg(args[0]).arg(file).args(&args[1..]).args(release.then_some("--release")), secs)
    }
    /// Stop at once if Tovi cannot even run a trivial program; every test would fail alike.
    pub fn smoke(&self) {
        let file = self.fresh("tovi");
        write(&file, "fn main() { println!(\"{}\", 1 + 2); }\n");
        let o = self.tovi(&["run", "--no-daemon"], &file, 20);
        if !o.ok() || o.stdout != b"3\n" {
            let hint = if o.signal == Some(9) { "\nmacOS kills a program file that was overwritten in place: delete it, then copy it again" } else { "" };
            die(&format!("{} cannot run a trivial program: {}{hint}\n{}", self.tovi.display(), o.status(), clip(&o.err_text(), 1000)));
        }
    }
    /// Build the library that watches memory.
    pub fn build_guard(&mut self) {
        let ext = if cfg!(target_os = "linux") { "so" } else { "dylib" };
        let (src, lib) = (self.fresh("c"), self.tmp().join(format!("guard{}.{ext}", std::process::id())));
        write(&src, include_str!("guard.c"));
        let mut c = Command::new(if cfg!(target_os = "linux") { "cc" } else { "clang" });
        if cfg!(target_os = "linux") {
            c.args(["-O2", "-shared", "-fPIC", "-o"]).arg(&lib).arg(&src);
        } else {
            c.args(["-O2", "-dynamiclib", "-o"]).arg(&lib).arg(&src);
        }
        let o = self.exec(&mut c, 60);
        if !o.ok() {
            die(&format!("cannot build guard.c: {}", clip(&o.err_text(), 1000)));
        }
        let _ = fs::remove_file(&src);
        self.guard = Some((lib, 0));
        // Rust's own start-up and printing never free a few blocks; this matters when rustc plays Tovi.
        let (file, bin) = (self.fresh("tovi"), self.fresh("bin"));
        write(&file, "fn main() { println!(\"hi\"); eprintln!(\"hi\"); }\n");
        let o = self.tovi(&["build", "--no-daemon", "-o", &bin.to_string_lossy()], &file, 20);
        if !o.ok() {
            die(&format!("tovi build: {}\n{}", o.status(), clip(&o.err_text(), 1000)));
        }
        let n = self.blocks(&bin).1.unwrap_or_else(|| die("a program ran, but did not load the library that watches its memory"));
        self.guard.as_mut().unwrap().1 = n;
        [file, bin].iter().for_each(|f| drop(fs::remove_file(f)));
    }
    /// Run with every use of memory watched, for which release builds must leave it to the system: the result, and the blocks still in use at the end.
    fn blocks(&self, bin: &Path) -> (Out, Option<u64>) {
        let (lib, base) = self.guard.as_ref().unwrap();
        let note = self.fresh("guard");
        let preload = if cfg!(target_os = "linux") { "LD_PRELOAD" } else { "DYLD_INSERT_LIBRARIES" };
        let o = self.exec(Command::new(bin).env(preload, lib).env("TOVI_GUARD", &note).env("TOVI_SYSTEM_MALLOC", "1"), 30);
        let n = fs::read_to_string(&note).ok().and_then(|t| t.split(' ').next()?.parse::<u64>().ok());
        let _ = fs::remove_file(&note);
        (o, n.map(|n| n.saturating_sub(*base)))
    }
    /// Run a program again with its memory watched. `plain` is its first run, which is given
    /// back with a note about what was found.
    pub fn watched(&self, bin: &Path, plain: Out) -> Out {
        if self.guard.is_none() {
            return plain;
        }
        let (o, left) = self.blocks(bin);
        let what = if o.timed_out {
            None
        } else if let Some(l) = o.err_text().lines().find(|l| l.starts_with("guard: ")) {
            // Without the address, which is another one every time.
            Some(l.split(" (").next().unwrap().to_string())
        } else if o.code != plain.code || o.stdout != plain.stdout {
            Some(format!("another result when freed and fresh memory is filled with nonsense: {}, {:?}", o.status(), clip(&o.out_text(), 300)))
        } else {
            left.filter(|n| *n > 0).map(|n| format!("leak: {n} blocks never freed"))
        };
        Out { memory: what, ..plain }
    }
    pub fn tovi_stop(&self) {
        tell(&mut GUARDIAN.lock().unwrap(), format_args!("serves {}\n", self.tovi.display()));
        self.exec(Command::new(&self.tovi).arg("stop"), 10);
    }
    /// Compile with the judge. `Err` holds rustc's messages.
    pub fn judge_build(&self, src: &Path, bin: &Path) -> Result<(), String> {
        let o = self.exec(Command::new(&self.rustc).args(JUDGE).args(self.release.then_some("-O")).args(["--crate-name", "judge", "-o"]).arg(bin).arg(src), 60);
        if o.ok() { Ok(()) } else { Err(format!("{}\n{}", o.status(), o.err_text())) }
    }
    /// Whether rustc without its optimizer gives this result. LLVM's changes the last digits
    /// of some functions, as when `2.0.powf(x)` becomes `exp2(x)`, and takes 2^64 rounds in one
    /// step after a wrapped `0..n - 1`; that is no fault of Tovi. Nor is a recursion that is endless
    /// after wrapping, which LLVM calculates: both must say then that their stack is full.
    pub fn plain_agrees(&self, src: &Path, got: &Out) -> bool {
        let bin = self.fresh("bin");
        let built = self.exec(Command::new(&self.rustc).args(JUDGE).args(["-Coverflow-checks=off", "--crate-name", "judge", "-o"]).arg(&bin).arg(src), 60);
        let o = built.ok().then(|| self.exec(&mut Command::new(&bin), if got.timed_out { 5 } else { 20 }));
        let _ = fs::remove_file(&bin);
        let full = |o: &Out| { let e = o.err_text(); e.contains("has overflowed its stack") || e.contains("usually a stack overflow") };
        o.is_some_and(|o| if got.timed_out { o.timed_out } else { (o.code == got.code || full(&o) && full(got)) && o.stdout == got.stdout })
    }
    /// Only ask whether the judge accepts the program.
    pub fn judge_check(&self, src: &Path) -> Result<(), String> {
        self.judge_check_as(src, &[])
    }
    /// The same with extra flags: `--test` to look inside tests, `--crate-type=lib` to
    /// allow a missing `main`.
    pub fn judge_check_as(&self, src: &Path, flags: &[&str]) -> Result<(), String> {
        let out = self.fresh("rmeta");
        let mut c = Command::new(&self.rustc);
        let o = self.exec(c.args(JUDGE).args(flags).args(["--crate-name", "judge", "--emit=metadata", "-o"]).arg(&out).arg(src), 60);
        let _ = fs::remove_file(&out);
        if o.ok() { Ok(()) } else { Err(format!("{}\n{}", o.status(), o.err_text())) }
    }
    /// Build and run with the judge.
    pub fn judge_run(&self, src: &Path) -> Result<Out, String> {
        let bin = self.fresh("bin");
        let r = self.judge_build(src, &bin).map(|()| self.exec(&mut Command::new(&bin), 20));
        let _ = fs::remove_file(&bin);
        r
    }
}

/// First line that carries an error, with numbers and quoted names blanked out, to group
/// like failures.
pub fn first_error(text: &str) -> String {
    let line = text.lines().find(|l| l.contains("error")).or(text.lines().next()).unwrap_or("");
    let mut s = String::new();
    let mut quoted = false;
    for c in line.chars().take(200) {
        if c == '`' {
            quoted = !quoted;
        } else if quoted {
            continue;
        }
        if !c.is_ascii_digit() {
            s.push(c);
        } else if !s.ends_with('#') {
            s.push('#');
        }
    }
    s
}

pub fn clip(s: &str, n: usize) -> String {
    let mut t: String = s.chars().take(n).collect();
    if t.len() < s.len() {
        t.push_str(" ...");
    }
    t
}
