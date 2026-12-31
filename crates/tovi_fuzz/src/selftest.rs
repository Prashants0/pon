//! `selftest`: checks these tools without Tovi. rustc plays the part of Tovi: played
//! straight nothing may be reported, and each deliberate fault must be caught.
use crate::util::*;
use crate::{fuzz, garbage, incremental, table};
use std::os::unix::fs::PermissionsExt;
use std::path::Path;

fn fake(work: &Path, fault: &str) -> Tools {
    let dir = work.join(format!("self_{fault}"));
    let _ = std::fs::remove_dir_all(&dir);
    let script = dir.join("tovi.sh");
    let mut t = Tools::new(script.clone(), dir.clone());
    let head = format!("#!/bin/sh\nV={fault}\nW={}\nR={}\n", t.tmp().display(), t.rustc.display());
    write(&script, head + include_str!("fake.sh"));
    std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
    t.build_guard();
    t
}

/// The path of a script that behaves like a perfect Tovi.
pub fn script(work: &Path, fault: &str) -> std::path::PathBuf {
    fake(work, fault).tovi
}

pub fn main(work: &Path, jobs: usize, only: Option<&str>) -> i32 {
    let fuzz = |t: &Tools| fuzz::main(t, &fuzz::Options { seed: 7, cases: 12, jobs, functions: 24, shrink_secs: 8, stop_after: 3, verbose: false });
    // Some faults need a rare case, so look longer, but only until one is found.
    let search = |t: &Tools| fuzz::main(t, &fuzz::Options { seed: 7, cases: 300, jobs, functions: 24, shrink_secs: 8, stop_after: 1, verbose: false });
    let reject = |t: &Tools| table::main(t, jobs, Some("im"), (1, 1), false);
    let garbage = |t: &Tools| garbage::main(t, &garbage::Options { seed: 1, cases: 500, jobs, judge: true, shrink_secs: 4, stop_after: 4 });
    let incremental = |t: &Tools| incremental::main(t, &incremental::Options { seed: 7, cases: 8, jobs, edits: 15, functions: 6, stop_after: 2 });
    // Faults in a cache show only with some luck; the first find ends the run.
    let longer = |t: &Tools| incremental::main(t, &incremental::Options { seed: 7, cases: 60, jobs, edits: 30, functions: 5, stop_after: 1 });
    type Run<'a> = &'a dyn Fn(&Tools) -> i32;
    let plan: [(&str, &str, Run, i32); 35] = [
        ("fuzz", "none", &fuzz, 0),
        ("fuzz", "wrap", &search, 1),
        ("fuzz", "edge", &search, 1),
        ("fuzz", "byref", &search, 1),
        ("fuzz", "floor", &search, 1),
        ("fuzz", "last", &search, 1),
        ("fuzz", "nocheck", &search, 1),
        ("fuzz", "buildonly", &search, 1),
        ("fuzz", "refuse", &search, 1),
        ("fuzz", "crash", &search, 1),
        ("fuzz", "internal", &search, 1),
        ("fuzz", "leak", &search, 1),
        ("fuzz", "twice", &search, 1),
        ("fuzz", "stale", &search, 1),
        ("fuzz", "beyond", &search, 1),
        ("fuzz", "reuse", &search, 1),
        ("fuzz", "message", &search, 1),
        ("fuzz", "format", &search, 1),
        ("fuzz", "indices", &search, 1),
        ("fuzz", "guard", &search, 1),
        ("fuzz", "bound", &search, 1),
        ("reject", "none", &reject, 0),
        ("reject", "acceptall", &reject, 1),
        ("reject", "lenient", &reject, 1),
        ("reject", "nomove", &|t| table::main(t, jobs, Some("move_"), (1, 1), false), 1),
        ("garbage", "none", &garbage, 0),
        ("garbage", "acceptall", &garbage, 1),
        ("garbage", "crash", &garbage, 1),
        ("garbage", "lenient", &garbage, 1),
        ("incremental", "none", &incremental, 0),
        ("incremental", "size", &longer, 1),
        ("incremental", "position", &longer, 1),
        ("incremental", "decl", &longer, 1),
        ("incremental", "forms", &longer, 1),
        ("incremental", "lives", &longer, 1),
    ];
    let mut lines = vec![];
    let mut bad = 0;
    for (command, fault, run, want) in plan {
        if only.is_some_and(|o| !format!("{command}-{fault}").contains(o)) {
            continue;
        }
        println!("\n===== {command} with fault `{fault}`");
        let got = run(&fake(work, fault));
        bad += (got != want) as i32;
        lines.push(format!("{} {command:<12} fault {fault:<10} exit {got}, wanted {want}", if got == want { "ok  " } else { "FAIL" }));
    }
    println!("\n{}", lines.join("\n"));
    (bad > 0) as i32
}
