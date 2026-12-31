//! `fuzz`: random valid programs, compared with rustc.
use crate::ast::*;
use crate::gen_::{self as generate};
use crate::interp::{self, End};
use crate::shrink;
use crate::util::*;
use std::collections::BTreeMap;
use std::path::Path;
use std::process::Command;
use std::sync::Mutex;
use std::time::{Duration, Instant};

pub struct Options {
    pub seed: u64,
    pub cases: usize,
    pub jobs: usize,
    pub functions: usize,
    pub shrink_secs: u64,
    pub stop_after: usize,
    pub verbose: bool,
}

/// How Tovi is asked to produce a result.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Mode {
    /// `tovi run --no-daemon`
    Run,
    /// `tovi build --no-daemon -o`, then the program it wrote, twice: plainly and with
    /// its memory watched
    Build,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Kind {
    /// A valid program was refused.
    Rejected,
    /// Exit code 2, a signal, or no answer in time.
    Crash,
    Timeout,
    /// It ran, but stdout or the exit code differ.
    Wrong,
    /// A mistake with memory that did not show in the result.
    Memory,
    /// It ended normally without freeing everything.
    Leak,
    /// The message of a panic or other text on stderr differs.
    Message,
}

pub fn tovi_run(t: &Tools, mode: Mode, file: &Path) -> Out {
    match mode {
        // Without overflow checks some loops never end; the judge took at most 2 seconds.
        Mode::Run => t.tovi(&["run", "--no-daemon"], file, if t.release { 8 } else { 20 }),
        Mode::Build => {
            let bin = t.fresh("bin");
            let o = t.tovi(&["build", "--no-daemon", "-o", &bin.to_string_lossy()], file, 20);
            if !o.ok() {
                return o;
            }
            if !bin.exists() {
                return Out { code: Some(2), stderr: b"tovi build exited 0 but wrote no file".to_vec(), ..o };
            }
            let o = t.exec(&mut Command::new(&bin), 20);
            let o = if o.timed_out { o } else { t.watched(&bin, o) };
            let _ = std::fs::remove_file(&bin);
            o
        }
    }
}

/// What a program wrote on stderr, without what differs by design: the place of a panic, the number of
/// its thread, the advice about RUST_BACKTRACE, and how the condition of an `assert!` is written.
fn told(o: &Out) -> String {
    let text = o.err_text();
    let mut out = String::new();
    for l in text.lines().filter(|l| !l.starts_with("note: ") && !l.starts_with("guard: ")) {
        if l.starts_with("assertion failed: ") {
            out += "assertion failed";
            break;
        }
        if l.contains("panicked at ") && l.ends_with(':') {
            // It may follow text without a line end, and rustc puts an empty line before it.
            out += &l[..l.find("thread '").or(l.find("panicked at ")).unwrap()];
            out.truncate(out.trim_end().len());
            out += "\npanicked\n";
            continue;
        }
        out += l;
        out.push('\n');
    }
    out.trim().into()
}

/// Compare Tovi with the judge. The programs never exit with 2, Tovi's own code for a crash. 1 is its code
/// for a refusal, but also that of a `main` that returns an error: then the compiler's messages tell.
pub fn differ(want: &Out, got: &Out) -> Option<Kind> {
    let refused = |o: &Out| o.stdout.is_empty() && o.err_text().lines().any(|l| l.starts_with("error["));
    if got.timed_out {
        Some(Kind::Timeout)
    } else if got.code == Some(1) && (want.code != Some(1) || refused(got) && !refused(want)) {
        Some(Kind::Rejected)
    } else if got.code == Some(2) || got.signal.is_some() {
        Some(Kind::Crash)
    } else if got.code != want.code || got.stdout != want.stdout {
        Some(Kind::Wrong)
    } else if let Some(what) = &got.memory {
        // After a panic or `exit` nothing is freed. Generated programs give `exit` other codes than 0.
        if what.starts_with("leak") { (want.code == Some(0)).then_some(Kind::Leak) } else { Some(Kind::Memory) }
    } else if told(want) != told(got) {
        Some(Kind::Message)
    } else {
        None
    }
}

/// What makes two failures the same: the kind of error without its details.
pub fn signature(kind: Kind, got: &Out) -> String {
    match (kind, &got.memory) {
        (Kind::Memory, Some(m)) if m.starts_with("guard") => m.clone(),
        (Kind::Memory, Some(m)) => m.split(':').next().unwrap().into(),
        (Kind::Rejected | Kind::Crash, _) => first_error(&got.err_text()),
        _ => String::new(),
    }
}

pub fn describe(want: &Out, got: &Out) -> String {
    let mut s = format!("rustc: {}\ntovi:   {}\n", want.status(), got.status());
    let (a, b) = (want.out_text(), got.out_text());
    if a != b {
        let line = a.lines().zip(b.lines()).position(|(x, y)| x != y).unwrap_or(a.lines().count().min(b.lines().count()));
        s += &format!("first different line of stdout, {}:\n  rustc: {:?}\n  tovi:   {:?}\n", line + 1, a.lines().nth(line), b.lines().nth(line));
    }
    if let Some(m) = &got.memory {
        s += &format!("memory: {m}\n");
    }
    if differ(want, got) == Some(Kind::Message) {
        s += &format!("rustc stderr:\n{}\n", clip(&want.err_text(), 1500));
    }
    if !got.stderr.is_empty() {
        s += &format!("tovi stderr:\n{}\n", clip(&got.err_text(), 1500));
    }
    s
}

#[derive(Default)]
struct Totals {
    programs: usize,
    runs: usize,
    ends: BTreeMap<&'static str, usize>,
    generator_bugs: Vec<String>,
    model_bugs: Vec<String>,
    /// Grouped by kind and first error line.
    found: BTreeMap<(Kind, String), (usize, String)>,
}

pub fn main(t: &Tools, o: &Options) -> i32 {
    let totals = Mutex::new(Totals::default());
    let start = Instant::now();
    parallel(o.cases, o.jobs, |i| one(t, o, i, &totals));
    let s = totals.into_inner().unwrap();
    println!("\n{} programs, {} runs compared with rustc in {:.1} s (seed {})", s.programs, s.runs, start.elapsed().as_secs_f64(), o.seed);
    println!("program endings: {}", s.ends.iter().map(|(k, v)| format!("{} {v}", if k.is_empty() { "normal" } else { k })).collect::<Vec<_>>().join(", "));
    for (name, list) in [("rejected by rustc (generator bugs)", &s.generator_bugs), ("interpreter differs from rustc (tool bugs)", &s.model_bugs)] {
        println!("{name}: {}", list.len());
        for x in list.iter().take(5) {
            println!("  {x}");
        }
    }
    let n: usize = s.found.values().map(|x| x.0).sum();
    println!("TOVI MISMATCHES: {n}");
    for ((kind, sig), (count, path)) in &s.found {
        println!("  {kind:?} x{count}  {sig}\n    {path}");
    }
    if n > 0 {
        1
    } else if s.generator_bugs.len() + s.model_bugs.len() > 0 {
        3
    } else {
        0
    }
}

/// Every case has its own seed, so any case can be repeated alone:
/// `--seed S --cases 1` with the seed printed for it.
pub fn case_seed(seed: u64, i: usize) -> u64 {
    seed.wrapping_add(i as u64)
}

fn one(t: &Tools, o: &Options, i: usize, totals: &Mutex<Totals>) -> bool {
    let seed = case_seed(o.seed, i);
    let mut r = Rng::new(seed);
    let (p, why) = generate::program(&mut r, o.functions, 5);
    let src = t.fresh("rs");
    write(&src, p.judge_text());
    let bin = t.fresh("bin");
    let built = t.judge_build(&src, &bin);
    let _ = std::fs::remove_file(&src);
    if let Err(e) = built {
        let path = t.failures.join(format!("generator_{seed}.rs"));
        write(&path, p.judge_text());
        let mut s = totals.lock().unwrap();
        s.programs += 1;
        s.generator_bugs.push(format!("{}: {}", path.display(), first_error(&e)));
        return true;
    }
    let mut bad = vec![];
    for which in 0..p.mains.len() {
        let want = t.exec(Command::new(&bin).arg(which.to_string()), if t.release { 2 } else { 20 });
        if t.release && (want.timed_out || want.signal.is_some()) {
            // Programs are made to end when overflow panics. Wrapping can turn one into an
            // endless loop or recursion, which says nothing about Tovi.
            *totals.lock().unwrap().ends.entry("endless when wrapping").or_default() += 1;
            continue;
        }
        let file = t.fresh("tovi");
        write(&file, p.text(which));
        let modes: &[Mode] = if t.tovi.as_os_str().is_empty() {
            &[]
        } else if which < 2 { &[Mode::Run, Mode::Build] } else { &[Mode::Run] };
        for &mode in modes {
            let got = tovi_run(t, mode, &file);
            totals.lock().unwrap().runs += 1;
            if let Some(kind) = differ(&want, &got) {
                // Comments and spacing differ from the file rustc saw, so ask about this very file.
                if let Err(e) = t.judge_check(&file) {
                    let path = t.failures.join(format!("generator_{seed}_{which}.rs"));
                    write(&path, p.text(which));
                    totals.lock().unwrap().generator_bugs.push(format!("{}: {}", path.display(), first_error(&e)));
                    break;
                }
                if t.release && matches!(kind, Kind::Wrong | Kind::Timeout) && t.plain_agrees(&file, &got) {
                    *totals.lock().unwrap().ends.entry("rustc -O differs from rustc").or_default() += 1;
                    continue;
                }
                bad.push((which, mode, kind, want.clone(), got));
                break;
            }
        }
        let _ = std::fs::remove_file(&file);
        let mut s = totals.lock().unwrap();
        *s.ends.entry(if which == 0 { "" } else { why[which - 1] }).or_default() += 1;
        if t.release {
            continue; // The interpreter only knows checked arithmetic.
        }
        let model = interp::run_main(&p, which);
        if !matches!(&model, End::Done(out, code, _) if *out == want.stdout && Some(*code) == want.code) && !matches!(model, End::TooLong) {
            let path = t.failures.join(format!("model_{seed}_{which}.tovi"));
            write(&path, p.text(which));
            let what = match model {
                End::Done(stdout, code, _) => describe(&want, &Out { code: Some(code), stdout, ..Out::default() }).replace("tovi: ", "model: "),
                other => clip(&format!("{other:?}"), 300),
            };
            s.model_bugs.push(format!("{}\n{what}", path.display()));
        }
    }
    let _ = std::fs::remove_file(&bin);
    for (which, mode, kind, want, got) in bad {
        let sig = format!("{mode:?} {}", signature(kind, &got));
        let path = t.failures.join(format!("fuzz_{seed}_{which}.tovi"));
        write(&path, p.text(which));
        let fresh = {
            let mut s = totals.lock().unwrap();
            let e = s.found.entry((kind, sig.clone())).or_insert((0, path.display().to_string()));
            e.0 += 1;
            // Shrinking is slow, so do it for the first few of each kind only.
            e.0 == 1 || (matches!(kind, Kind::Wrong | Kind::Leak) && e.0 <= 3)
        };
        let mut note = format!("seed {seed}, {mode:?}, {kind:?}\n{}", describe(&want, &got));
        if fresh && o.shrink_secs > 0 {
            let small = t.failures.join(format!("fuzz_{seed}_{which}_small.tovi"));
            let one = Prog { mains: vec![p.mains[which].clone()], ..p.clone() };
            match shrink::shrink(t, one, mode, kind, Duration::from_secs(o.shrink_secs)) {
                Some((q, want, got)) => {
                    write(&small, q.text(0));
                    note += &format!("\nshrunk to {}\n{}", small.display(), describe(&want, &got));
                    let mut s = totals.lock().unwrap();
                    if let Some(e) = s.found.get_mut(&(kind, sig)) {
                        e.1 = small.display().to_string();
                    }
                }
                None => note += "\ndid not happen again when run alone (flaky?)\n",
            }
        }
        write(&path.with_extension("txt"), &note);
        eprintln!("--- mismatch {}\n{note}", path.display());
    }
    let mut s = totals.lock().unwrap();
    s.programs += 1;
    if o.verbose && s.programs % 20 == 0 {
        eprintln!("{} programs, {} runs", s.programs, s.runs);
    }
    s.found.values().map(|x| x.0).sum::<usize>() < o.stop_after
}
