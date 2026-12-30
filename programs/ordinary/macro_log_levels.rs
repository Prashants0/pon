//! Logging with levels that a build decides, and places in the source.
use std::cell::{Cell, RefCell};
use std::fmt;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Level { Trace, Debug, Info, Warn, Error }

pub struct Record<'a> {
    level: Level,
    module: &'static str,
    line: u32,
    args: fmt::Arguments<'a>,
}

pub struct Logger {
    lines: RefCell<Vec<String>>,
    least: Cell<Level>,
    dropped: Cell<usize>,
}

impl Logger {
    pub fn new(least: Level) -> Self {
        Logger { lines: RefCell::default(), least: Cell::new(least), dropped: Cell::new(0) }
    }
    pub fn log(&self, r: Record<'_>) {
        if r.level < self.least.get() {
            self.dropped.set(self.dropped.get() + 1);
            return;
        }
        let mark = match r.level {
            Level::Trace => '.',
            Level::Debug => 'd',
            Level::Info => 'i',
            Level::Warn => '!',
            Level::Error => 'E',
        };
        let place = r.module.rsplit("::").next().unwrap_or("?");
        self.lines.borrow_mut().push(format!("{mark} {}:{} {}", if place.is_empty() { "?" } else { "m" }, r.line, r.args));
    }
}

macro_rules! log {
    ($logger:expr, $level:expr, $($arg:tt)+) => {
        $logger.log(Record { level: $level, module: module_path!(), line: line!(), args: format_args!($($arg)+) })
    };
}
macro_rules! error { ($l:expr, $($arg:tt)+) => { log!($l, Level::Error, $($arg)+) }; }
macro_rules! warning { ($l:expr, $($arg:tt)+) => { log!($l, Level::Warn, $($arg)+) }; }
macro_rules! info { ($l:expr, $($arg:tt)+) => { log!($l, Level::Info, $($arg)+) }; }
macro_rules! debug {
    ($l:expr, $($arg:tt)+) => {
        if cfg!(debug_assertions) { log!($l, Level::Debug, $($arg)+) }
    };
}
#[cfg(debug_assertions)]
macro_rules! trace { ($l:expr, $($arg:tt)+) => { log!($l, Level::Trace, $($arg)+) }; }
#[cfg(not(debug_assertions))]
macro_rules! trace { ($($t:tt)*) => { () }; }

macro_rules! timed {
    ($log:expr, $what:literal, $body:block) => {{
        trace!($log, "begin {}", $what);
        let result = $body;
        trace!($log, "end {what}", what = $what);
        result
    }};
}

fn collatz(log: &Logger, mut n: u64) -> usize {
    let start = n;
    let mut steps = 0;
    while n != 1 {
        n = if n % 2 == 0 { n / 2 } else { n.checked_mul(3).and_then(|n| n.checked_add(1)).unwrap_or(1) };
        steps += 1;
        if steps == 100 {
            warning!(log, "{start} takes long, is at {n:>5}");
        }
    }
    debug!(log, "{} took {:03} steps", start, steps);
    steps
}

const OS: &str = if cfg!(target_os = "macos") {
    "mac"
} else if cfg!(any(target_os = "linux", target_os = "windows")) {
    "linux or windows"
} else {
    "another"
};

#[cfg(unix)]
fn separator() -> char { '/' }
#[cfg(windows)]
fn separator() -> char { '\\' }

fn main() {
    let log = Logger::new(Level::Debug);
    let best = timed!(log, "search", { (1..60u64).map(|n| (collatz(&log, n), n)).max() });
    info!(log, "best: {best:?}");
    if let Some((steps, _)) = best {
        if steps > 50 { error!(log, "too many: {steps:#x}"); }
    }
    let lines = log.lines.borrow();
    println!("{} lines, dropped {}", lines.len(), log.dropped.get());
    for l in lines.iter().filter(|l| !l.starts_with('d')) {
        println!("{l}");
    }
    println!("{}", lines.iter().filter(|l| l.starts_with('d')).nth(26).map_or("none", |s| s.as_str()));
    println!("{OS} {:?} {}", separator(), std::path::MAIN_SEPARATOR == separator());
    println!("{}", if cfg!(debug_assertions) { "debug" } else { "release" });
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn least_level() {
        let log = Logger::new(Level::Warn);
        info!(log, "no");
        error!(log, "yes {}", 1);
        assert_eq!(log.lines.borrow().len(), 1);
        assert!(log.lines.borrow()[0].ends_with("yes 1"), "{:?}", log.lines);
        assert_eq!(log.dropped.get(), 1);
    }
}
