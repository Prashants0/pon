use std::io::prelude::*;
use std::io::{self, Cursor, IsTerminal, LineWriter, SeekFrom};
use std::ops::ControlFlow;

#[derive(Debug)]
struct LineCollector {
    flushes: Vec<String>,
}

impl LineCollector {
    fn new() -> Self {
        Self { flushes: Vec::new() }
    }
}

impl Write for LineCollector {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.flushes
            .push(String::from_utf8_lossy(buf).into_owned());
        Ok(buf.len())
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

fn scan_records(input: &str, budget: usize) -> (Vec<String>, ControlFlow<(usize, String), usize>) {
    let mut kept = Vec::new();
    let mut writer = LineWriter::with_capacity(16, LineCollector::new());
    let mut cursor = Cursor::new(input.as_bytes());
    let mut line = String::new();
    let mut lines = Vec::new();
    loop {
        line.clear();
        let n = cursor.read_line(&mut line).unwrap();
        if n == 0 {
            break;
        }
        lines.push(line.clone());
    }
    cursor.seek(SeekFrom::Start(0)).unwrap();
    let total_bytes = cursor.fill_buf().unwrap().len();

    let status = lines.iter().enumerate().try_fold(0usize, |used, (idx, raw)| {
        let trimmed = raw.trim();
        if trimmed.starts_with('#') || trimmed.is_empty() {
            return ControlFlow::Continue(used);
        }
        if trimmed == "STOP" {
            return ControlFlow::Break((idx, String::from("stop marker")));
        }
        let next = used + trimmed.len();
        if next > budget {
            return ControlFlow::Break((idx, format!("budget exceeded at {next}/{budget}")));
        }
        writeln!(writer, "{idx}:{trimmed}").unwrap();
        ControlFlow::Continue(next)
    });

    let collected = writer.into_inner().unwrap();
    for chunk in collected.flushes {
        kept.push(chunk);
    }
    println!("total_bytes={total_bytes}");
    (kept, status)
}

fn first_over_limit(nums: &[i32], limit: i32) -> ControlFlow<i32> {
    nums.iter().try_for_each(|&n| {
        if n > limit {
            ControlFlow::Break(n)
        } else {
            ControlFlow::Continue(())
        }
    })
}

fn main() {
    let script = "# comment\nalpha\nbeta\n\ngamma\nSTOP\ndelta\n";
    let (lines1, status1) = scan_records(script, 100);
    println!("run1={lines1:?} status={status1:?}");

    let (lines2, status2) = scan_records("one\ntwo\nthree\nfour\n", 8);
    println!(
        "run2={lines2:?} break={:?} cont={:?}",
        status2.clone().break_value(),
        status2.continue_value()
    );

    let hit = first_over_limit(&[2, 5, 9, 14, 3], 10);
    let miss = first_over_limit(&[2, 5, 9], 10);
    println!(
        "hit={:?} miss={:?}",
        hit.map_break(|v| v * 10),
        miss.map_continue(|_| "clean")
    );

    // Check IsTerminal on standard streams (piped under test harness -> false).
    let tty_flags = (
        io::stdin().is_terminal(),
        io::stdout().is_terminal(),
        io::stderr().is_terminal(),
    );
    println!("tty={tty_flags:?}");
}
