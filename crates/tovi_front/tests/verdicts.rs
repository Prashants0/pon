//! Which programs are accepted, with the code of the first error if not, and
//! whether rustc agrees. In `verdicts.txt` every line is `EXPECTED | SOURCE`:
//! `ok` for accepted by both, `CODE` for rejected by both, and `rust CODE` for
//! valid Rust that Tovi does not support. `\N`, `\R` and `\B` stand for
//! newline, carriage return and U+202E; `fn main() {}` is added if missing.
mod common;
use common::*;
use std::sync::atomic::{AtomicUsize, Ordering};

fn samples() -> Vec<(&'static str, String)> {
    include_str!("verdicts.txt").lines().filter(|l| !l.trim().is_empty() && !l.starts_with("//")).map(|l| {
        let (want, src) = l.split_once(" | ").expect(l);
        let mut src = src.replace("\\N", "\n").replace("\\R", "\r").replace("\\B", "\u{202E}");
        if !src.contains("fn main") { src += "\nfn main() {}\n" }
        (want.trim(), src)
    }).collect()
}

fn ours(src: &str) -> String {
    match compile(src) { Ok(_) => "ok".into(), Err(d) => d[0].code.into() }
}

#[test]
fn verdicts() {
    let mut wrong = 0;
    for (want, src) in samples() {
        let got = ours(&src);
        if got != want.trim_start_matches("rust ") {
            eprintln!("expected {want}, got {got}: {src:?}");
            wrong += 1;
        }
    }
    assert_eq!(wrong, 0);
}

#[test]
fn rustc_agrees() {
    if !have_rustc() { return }
    let (samples, dir, next, wrong) = (samples(), temp_dir("verdicts"), AtomicUsize::new(0), AtomicUsize::new(0));
    std::thread::scope(|s| {
        for _ in 0..8 {
            s.spawn(|| while let Some((want, src)) = samples.get(next.fetch_add(1, Ordering::Relaxed)) {
                let id = src.as_ptr() as usize;
                let r = rustc_accepts(src, &dir, id);
                let valid = *want == "ok" || want.starts_with("rust ");
                if r.is_ok() != valid {
                    eprintln!("we say {want}, rustc says {r:?}: {src:?}");
                    wrong.fetch_add(1, Ordering::Relaxed);
                }
            });
        }
    });
    assert_eq!(wrong.into_inner(), 0);
}
