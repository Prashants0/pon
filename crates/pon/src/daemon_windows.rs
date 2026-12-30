//! The background process on Windows. One thread has all that is remembered, compiles, and looks after tests. Another one
//! waits for commands and gives each a thread of its own, which reads what is asked and writes the answer.
use crate::exec::{self, Request, Step, TestRun};
use crate::files::Place as Stands;
use crate::place::{self, Place};
use crate::proto;
use crate::remembered::{Kept, Remembered};
use crate::sys::{Event, Queue};
use std::fs::File;
use std::io::{Read, Write};
use std::os::windows::ffi::OsStringExt;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

/// A single compilation that takes longer than this is a compiler bug. The process is ended so that it cannot block everyone;
/// callers then work alone.
const COMPILE_LIMIT: Duration = Duration::from_secs(60);
const HOUSEKEEPING: Duration = Duration::from_secs(60);
/// How soon a new command and the end of an old one are seen while tests run.
const WHILE_TESTING: Duration = Duration::from_millis(5);
/// Larger files are refused.
pub const MAX_SOURCE: usize = 1 << 28;

enum Message { Stop, Do(Job), Answered }
/// `base`: the folder where the command says that the file is; `path` leads through no links.
struct Job { req: Request, path: PathBuf, base: PathBuf, source: Vec<u8>, read: Duration, pipe: Arc<File>, reply: Sender<Vec<u8>> }
struct Tests { run: TestRun, path: PathBuf, pipe: Arc<File>, reply: Sender<Vec<u8>> }

/// When the compilation that runs now has begun, in milliseconds after `began`, from 1 on.
static BUSY: AtomicU64 = AtomicU64::new(0);
fn began() -> Instant { static T: OnceLock<Instant> = OnceLock::new(); *T.get_or_init(Instant::now) }
fn now() -> u64 { began().elapsed().as_millis() as u64 + 1 }

/// Entry point of the hidden `__daemon` command.
pub fn main(scope: &str, key: &str) -> i32 {
    let number = |s| u64::from_str_radix(s, 16).unwrap_or(0);
    let place = Place { scope: number(scope), key: number(key) };
    if place::compiler_key().ok() != Some(place.key) || !pon_link::may_stay() { return 2 }
    // Somebody else was faster.
    let Ok(first) = place.listen(true) else { return 0 };
    let key = place.key;
    let (to, from) = channel();
    let threads = [
        std::thread::Builder::new().spawn(move || listen(&place, first, to)),
        std::thread::Builder::new().spawn(watch),
        std::thread::Builder::new().spawn(pon_link::sweep),
    ];
    if threads.iter().any(|t| t.is_err()) { return 2 }
    let mut d = Daemon { files: Remembered::default(), tests: vec![], dying: vec![], queue: Queue::default(), answering: 0 };
    d.serve(from, key);
    let left: Vec<_> = d.tests.drain(..).flat_map(|t| t.run.cancel(&d.queue)).chain(d.dying).collect();
    for pid in left { let _ = pon_link::wait(pid); }
    0
}

fn listen(place: &Place, first: File, to: Sender<Message>) {
    let mut pipe = first;
    loop {
        let good = place::accept(&pipe);
        // The next end is there before this one is served, so that the name never goes. There are 255 at most.
        let next = loop {
            match place.listen(false) { Ok(p) => break p, Err(_) => std::thread::sleep(Duration::from_millis(1)) }
        };
        let pipe = std::mem::replace(&mut pipe, next);
        let (key, to) = (place.key, to.clone());
        // If there is no thread, the pipe is closed, and the command does the work itself. So it does after anything odd.
        if good { let _ = std::thread::Builder::new().spawn(move || answer(pipe, key, to)); }
    }
}

fn watch() {
    loop {
        std::thread::sleep(Duration::from_secs(1));
        let since = BUSY.load(Relaxed);
        if since != 0 && now().saturating_sub(since) > COMPILE_LIMIT.as_millis() as u64 { place::end_us(); }
    }
}

fn answer(pipe: File, key: u64, to: Sender<Message>) {
    if !place::client_is_us(&pipe) { return }
    let part = |most: usize| {
        let mut n = [0; 4];
        (&pipe).read_exact(&mut n).ok()?;
        let n = u32::from_le_bytes(n) as usize;
        if n > most { return None }
        let mut b = vec![0; n];
        (&pipe).read_exact(&mut b).ok()?;
        Some(b)
    };
    let Some(body) = part(proto::MAX_REQUEST) else { return };
    let t = Instant::now();
    if body == proto::STOP[4..] { let _ = to.send(Message::Stop); return }
    let Some(req) = proto::decode(key, &body) else { return };
    let (Some(path), Some(base), Some(source)) = (part(1 << 17), part(1 << 17), part(MAX_SOURCE)) else { return };
    let name = |b: Vec<u8>| PathBuf::from(std::ffi::OsString::from_wide(&b.chunks_exact(2).map(|b| u16::from_le_bytes([b[0], b[1]])).collect::<Vec<_>>()));
    let (pipe, (reply, text)) = (Arc::new(pipe), channel());
    if to.send(Message::Do(Job { req, path: name(path), base: name(base), source, read: t.elapsed(), pipe: pipe.clone(), reply })).is_err() { return }
    // No answer comes if the command is gone.
    if let Ok(text) = text.recv() { let _ = (&*pipe).write_all(&text); }
    drop(pipe);
    let _ = to.send(Message::Answered);
}

struct Daemon {
    files: Remembered,
    tests: Vec<Tests>,
    /// Killed processes that still have to be waited for.
    dying: Vec<i32>,
    queue: Queue,
    /// Commands whose answer is not written yet.
    answering: usize,
}

impl Daemon {
    fn serve(&mut self, from: Receiver<Message>, key: u64) {
        let idle = std::env::var("PON_IDLE_MS").ok().and_then(|v| v.parse().ok()).map_or(Duration::from_secs(30 * 60), Duration::from_millis);
        let tick = HOUSEKEEPING.min(idle);
        let (mut last_used, mut last_tick) = (Instant::now(), Instant::now());
        loop {
            let running = !self.tests.is_empty() || !self.dying.is_empty();
            let next = if running { from.try_recv().map_err(|_| RecvTimeoutError::Timeout) } else { from.recv_timeout(tick) };
            match next {
                Ok(Message::Stop) | Err(RecvTimeoutError::Disconnected) => return,
                Ok(Message::Do(job)) => {
                    self.answering += 1;
                    last_used = Instant::now();
                    self.work(job);
                }
                Ok(Message::Answered) => { self.answering -= 1; last_used = Instant::now(); }
                Err(RecvTimeoutError::Timeout) => {}
            }
            if !self.tests.is_empty() || !self.dying.is_empty() { self.look_after_tests(); }
            if last_tick.elapsed() >= tick {
                last_tick = Instant::now();
                // The compiler was rebuilt or removed: nobody new will come.
                let forgotten = place::compiler_key().ok() != Some(key);
                if self.answering == 0 && (forgotten || last_used.elapsed() >= idle) { return }
            }
        }
    }

    fn work(&mut self, job: Job) {
        let Job { req, path, base, source, read, pipe, reply } = job;
        BUSY.store(now(), Relaxed);
        let mut req = req;
        let Kept { engine, disk, made } = self.files.of(&path);
        engine.outside = proto::outside(&mut req, Some(base.clone()));
        disk.begin();
        let step = exec::execute(engine, &req, source, &mut Stands { file: &req.file, base, files: disk, made, crates: &req.crates, helps: true }, read, None);
        disk.end();
        BUSY.store(0, Relaxed);
        match step {
            Step::Asks => {
                let mut out = vec![];
                proto::frame(&mut out, proto::ASKING, &[]);
                let _ = reply.send(out);
            }
            Step::Done(d) => send(&reply, &d),
            Step::Test(run) => {
                let mut text = vec![];
                if !run.is_done() { proto::frame(&mut text, proto::TESTING, &[]); }
                // The pipe has room for that. A command that does not get it is gone, and nothing starts.
                if (&*pipe).write_all(&text).is_ok() { self.tests.push(Tests { run, path, pipe, reply }) }
            }
            Step::Leave => {} // It gets no answer, and does the work itself.
            Step::Run(_) => {} // Programs are started by the command itself.
        }
    }

    fn look_after_tests(&mut self) {
        let mut i = 0;
        while i < self.tests.len() {
            let t = &mut self.tests[i];
            // A command that ended early takes its tests along.
            if place::is_gone(&t.pipe) { self.dying.extend(self.tests.swap_remove(i).run.cancel(&self.queue)); continue }
            t.run.on_time();
            t.run.start_more(&self.queue, None);
            if !t.run.is_done() { i += 1; continue }
            let t = self.tests.swap_remove(i);
            self.files.tested(Some(&t.path), &t.run);
            send(&t.reply, &t.run.finish());
        }
        if self.tests.is_empty() && self.dying.is_empty() { return }
        for event in self.queue.wait(Some(WHILE_TESTING)) {
            match event {
                Event::Readable(fd) => { self.tests.iter_mut().any(|t| t.run.on_readable(fd, &self.queue)); }
                Event::Exited(pid) => match self.dying.iter().position(|&p| p == pid) {
                    Some(i) => { self.dying.swap_remove(i); let _ = pon_link::wait(pid); }
                    None => { self.tests.iter_mut().any(|t| t.run.on_exit(pid, &self.queue)); }
                },
            }
        }
    }
}

fn send(reply: &Sender<Vec<u8>>, d: &exec::Done) {
    let mut out = vec![];
    proto::answer(&mut out, d);
    let _ = reply.send(out);
}
