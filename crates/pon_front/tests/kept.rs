//! Random functions that keep references, compared with rustc: none may be accepted that
//! rustc refuses, few may be refused that it accepts, and the others must do the same.
//! `PON_FUZZ_SEED` and `PON_FUZZ_ROUNDS` choose what to run, `PON_FUZZ_WHY` tells what only
//! Pon refuses, and into the directory `PON_FUZZ_OUT` go programs with what they print.
#[path = "common/kept.rs"]
mod kept;
mod common;
use common::*;
use kept::{PRELUDE, Rng, function};
use std::collections::BTreeMap;

/// The errors of rustc for the functions of one file, each on the line given.
fn rustc_errors(src: &str, dir: &std::path::Path) -> BTreeMap<u32, String> {
    let file = dir.join("kept.rs");
    std::fs::write(&file, format!("{src}#[allow(warnings)] fn main() {{}}\n")).unwrap();
    let out = rustc(std::process::Command::new("rustc").args(["--edition", "2024", "--emit=metadata", "--error-format=short", "-Awarnings", "-o"])
        .arg(dir.join("kept.rmeta")).arg(&file), dir);
    let text = String::from_utf8_lossy(&out.stderr);
    let mut errors = BTreeMap::new();
    for l in text.lines() {
        let Some((at, e)) = l.split_once(": error") else { continue };
        errors.entry(at.split(':').nth_back(1).unwrap().parse().unwrap()).or_insert(e.to_string());
    }
    assert_eq!(errors.is_empty(), out.status.success(), "{text}");
    errors
}

#[test]
fn random_borrows_agree_with_rustc() {
    if !have_rustc() { return }
    let mut hunt = Hunt::default();
    let var = |n: &str| std::env::var(n).ok().and_then(|s| s.parse().ok());
    let (seed, rounds) = (var("PON_FUZZ_SEED").unwrap_or(1), var("PON_FUZZ_ROUNDS").unwrap_or(2));
    let (why, out) = (std::env::var("PON_FUZZ_WHY").is_ok(), std::env::var("PON_FUZZ_OUT").ok());
    let dir = temp_dir("kept");
    let (mut both, mut neither, mut wrong, mut refused) = (0, 0, 0, BTreeMap::<String, usize>::new());
    for round in 0..rounds {
        let mut r = Rng(seed + round);
        let cases: Vec<String> = (0..1000).map(|n| function(&mut r, n)).collect();
        let first = PRELUDE.matches('\n').count() as u32 + 1;
        let theirs = rustc_errors(&format!("{PRELUDE}{}", cases.concat()), &dir);
        let (mut srcs, mut ours, mut good) = (vec![], vec![], vec![]);
        for (n, case) in cases.iter().enumerate() {
            let line = first + 2 * n as u32;
            // Some cannot be called twice, or their arguments not be shown afterwards.
            let runs = !theirs.contains_key(&(line + 1));
            let src = if runs { format!("{PRELUDE}{case}fn main() {{ r{n}(); }}\n") } else { format!("{PRELUDE}{}\nfn main() {{ }}\n", case.lines().next().unwrap()) };
            let Some(ours_p) = hunt.check(&src, theirs.get(&line).map(String::as_str)) else { continue };
            match (ours_p, theirs.get(&line)) {
                (Ok(_), None) if !runs => both += 1,
                (Ok(p), None) => {
                    both += 1;
                    let Ok(end) = attempt(|| run(&p, "main", 300_000)) else { wrong += 1; hunt.note("broken", &src); continue };
                    if end.1 != End::GaveUp { srcs.push(src); ours.push(end); good.push(n) }
                }
                (Ok(_), Some(e)) => { wrong += 1; hunt.accepted(e, &src) }
                (Err(d), Some(e)) => {
                    neither += 1;
                    if why { eprintln!("-- neither {} // {}\n{case}", d[0].code, &e[1..6]) }
                }
                (Err(d), None) => {
                    if why { eprintln!("== only here {}: {} `{}`\n{case}", d[0].code, d[0].message, &src[d[0].start as usize..d[0].end as usize]) }
                    *refused.entry(d[0].code.to_string()).or_default() += 1;
                }
            }
        }
        let theirs = hunt.runs(&srcs, &dir);
        let mut program = (String::new(), String::new(), String::new());
        for ((n, a), b) in good.iter().zip(&ours).zip(&theirs) {
            if b.1 == End::GaveUp { continue }
            if a.0 != b.0 || !same_end(&a.1, &b.1) { wrong += 1; hunt.note("differs", &format!("{PRELUDE}{}fn main() {{ r{n}(); }}", cases[*n])); continue }
            if a.1 == End::Done {
                program.0 += &cases[*n];
                program.1 += &format!("println!(\"#{n}\"); r{n}(); ");
                program.2 += &format!("#{n}\n{}", a.0);
            }
        }
        if let Some(out) = &out {
            std::fs::write(format!("{out}/{}.pon", seed + round), format!("{PRELUDE}{}fn main() {{ {}}}\n", program.0, program.1)).unwrap();
            std::fs::write(format!("{out}/{}.out", seed + round), program.2).unwrap();
        }
    }
    let only = refused.values().sum::<usize>();
    eprintln!("seed {seed}: {both} accepted by both, {neither} by neither, {only} only by rustc {refused:?}, {wrong} wrong");
    hunt.finish(&temp_dir("reduce_kept"));
    assert_eq!(wrong, 0);
    assert!(both as u64 > 250 * rounds && neither as u64 > 150 * rounds && only * 6 < both, "{both} {neither} {only}");
}
