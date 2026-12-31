//! Independent checks for Tovi. rustc is the judge: every program Tovi accepts must
//! print the same and exit the same as rustc's debug build of the same file, and free
//! the memory it took.
mod ast;
mod bench;
mod fuzz;
#[path = "gen.rs"]
mod gen_;
mod garbage;
mod incremental;
mod infer;
mod interp;
mod library;
mod selftest;
mod modules;
mod shrink;
mod table;
#[path = "../../tovi/src/trees.rs"]
mod trees;
mod util;

use std::path::PathBuf;
use util::*;

const HELP: &str = "\
Usage: tovi_fuzz COMMAND --tovi PATH [options]

  fuzz         random valid programs, compared with rustc
                 --seed N --cases N --functions N (per program) --shrink SECONDS (0: off)
                 --stop-after N (mismatches) --verbose
                 --no-choices (also for incremental, gen and coverage: no enums, Option, Result, tuples, patterns)
                 --release compares `tovi --release` with `rustc -O`
                 --tovi none checks only the generator against rustc
                 built programs also run with memory watched: leaks, double frees, use after free
  reject       fixed invalid programs Tovi must refuse, and tricky valid ones it must run
                 --only TEXT (cases whose name or table contains it, such as borrow_) --verbose (what rustc says)
                 --part 2/3 (the second of three parts)
                 --tovi none checks only the tables against rustc
  garbage      damaged programs: no crash, no hang, nothing accepted that rustc refuses
                 --seed N --cases N --shrink SECONDS --no-rustc (crashes and hangs only)
  incremental  random edits: the background process against --no-daemon
                 --seed N --cases N --edits N --functions N
  modules      random programs of many modules, compared with rustc
                 --seed N --cases N --functions N (items per program)
  bench        build, edit and running time against clang, rustc and zig
                 --functions N --repeats N --only build,edit,run --no-zig
                 --programs nbody,sort (for the running time; all if not given)
  selftest     test these tools with rustc playing Tovi, with and without faults
                 --only TEXT (such as fuzz-wrap)
  gen          print one program: --seed N --functions N --entry N
  coverage     how much generated code really runs: --seed N --cases N
  fake         write a script that plays Tovi and print its path: --fault NAME

All: --work DIR for temporary files and saved failures, --jobs N (default 4).
Exit code: 0 nothing found, 1 Tovi is wrong, 2 usage, 3 only a fault in these tools.";

struct Args(Vec<(String, Option<String>)>);

impl Args {
    fn text(&self, k: &str) -> Option<&str> {
        self.0.iter().find(|x| x.0 == k).map(|x| x.1.as_deref().unwrap_or(""))
    }
    fn has(&self, k: &str) -> bool {
        self.text(k).is_some()
    }
    fn num(&self, k: &str, default: u64) -> u64 {
        self.text(k).map_or(default, |v| v.parse().unwrap_or_else(|_| die(&format!("--{k} needs a number, got {v:?}"))))
    }
}

fn main() {
    if std::env::args().nth(1).as_deref() == Some("__guardian") {
        return guardian();
    }
    // The generator, interpreter and shrinker recurse deeply.
    let t = std::thread::Builder::new().stack_size(256 << 20).spawn(real_main).expect("thread");
    let code = t.join().unwrap_or(2);
    dismiss();
    std::process::exit(code);
}

fn real_main() -> i32 {
    let raw: Vec<String> = std::env::args().skip(1).collect();
    let Some(command) = raw.first().cloned() else { die(HELP) };
    if matches!(command.as_str(), "help" | "--help" | "-h") {
        println!("{HELP}");
        return 0;
    }
    let mut args = Args(vec![]);
    let mut i = 1;
    while i < raw.len() {
        let Some(k) = raw[i].strip_prefix("--") else { die(&format!("unexpected argument {:?}\n{HELP}", raw[i])) };
        let v = raw.get(i + 1).filter(|v| !v.starts_with("--")).cloned();
        i += 1 + v.is_some() as usize;
        args.0.push((k.into(), v));
    }
    let work = args.text("work").map_or_else(|| std::env::temp_dir().join("tovi_fuzz"), PathBuf::from);
    let tovi = || {
        let p = PathBuf::from(args.text("tovi").unwrap_or_else(|| die("--tovi PATH is required")));
        p.canonicalize().unwrap_or_else(|e| die(&format!("--tovi {}: {e}", p.display())))
    };
    let tools = || {
        let mut t = Tools::new(tovi(), work.clone());
        t.release = args.has("release");
        t.smoke();
        if matches!(command.as_str(), "fuzz" | "reject") {
            t.build_guard();
        }
        t
    };
    // `--tovi none` checks these tools against rustc alone.
    let maybe = || {
        if args.text("tovi") != Some("none") {
            return tools();
        }
        let mut t = Tools::new(PathBuf::new(), work.clone());
        t.release = args.has("release");
        t
    };
    gen_::CHOICES.store(!args.has("no-choices"), std::sync::atomic::Ordering::Relaxed);
    let seed = args.num("seed", 1);
    let jobs = args.num("jobs", 4) as usize;
    match command.as_str() {
        "fuzz" => {
            let o = fuzz::Options {
                seed,
                cases: args.num("cases", 100) as usize,
                jobs,
                functions: args.num("functions", 24) as usize,
                shrink_secs: args.num("shrink", 60),
                stop_after: args.num("stop-after", 20) as usize,
                verbose: args.has("verbose"),
            };
            fuzz::main(&maybe(), &o)
        }
        "reject" => {
            let part = args.text("part").unwrap_or("1/1");
            let part = part.split_once('/').and_then(|(k, n)| Some((k.parse().ok()?, n.parse().ok()?)));
            let Some(part) = part.filter(|&(k, n)| 0 < k && k <= n) else { die("--part needs two numbers, such as 2/3") };
            table::main(&maybe(), jobs, args.text("only"), part, args.has("verbose"))
        }
        "garbage" => {
            let o = garbage::Options {
                seed,
                cases: args.num("cases", 1000) as usize,
                jobs,
                judge: !args.has("no-rustc"),
                shrink_secs: args.num("shrink", 20),
                stop_after: args.num("stop-after", 40) as usize,
            };
            garbage::main(&tools(), &o)
        }
        "incremental" => {
            let o = incremental::Options {
                seed,
                cases: args.num("cases", 20) as usize,
                jobs,
                edits: args.num("edits", 40) as usize,
                functions: args.num("functions", 8) as usize,
                stop_after: args.num("stop-after", 10) as usize,
            };
            incremental::main(&tools(), &o)
        }
        "modules" => {
            let o = fuzz::Options { seed, cases: args.num("cases", 100) as usize, jobs, functions: args.num("functions", 30) as usize, shrink_secs: 0, stop_after: args.num("stop-after", 20) as usize, verbose: false };
            modules::main(&tools(), &o)
        }
        "selftest" => selftest::main(&work, jobs, args.text("only")),
        "fake" => {
            println!("{}", selftest::script(&work, args.text("fault").unwrap_or("none")).display());
            0
        }
        "bench" => {
            let o = bench::Options {
                functions: args.num("functions", 3000) as usize,
                repeats: args.num("repeats", 3) as usize,
                only: args.text("only").unwrap_or("").into(),
                programs: args.text("programs").map_or(vec![], |p| p.split(',').map(String::from).collect()),
                zig: !args.has("no-zig") && std::process::Command::new("zig").arg("version").output().is_ok(),
                tovi: args.text("tovi") != Some("none"),
            };
            bench::main(&maybe(), &o)
        }
        "gen" => {
            let (p, _) = gen_::program(&mut Rng::new(seed), args.num("functions", 24) as usize, 5);
            print!("{}", p.text((args.num("entry", 0) as usize).min(p.mains.len() - 1)));
            0
        }
        "coverage" => {
            // How much of the generated code really runs, and how calls end.
            let (mut ran, mut all, mut lines) = (0, 0, 0);
            let mut ends = std::collections::BTreeMap::new();
            for i in 0..args.num("cases", 100) as usize {
                let (mut p, why) = gen_::program(&mut Rng::new(fuzz::case_seed(seed, i)), args.num("functions", 24) as usize, 5);
                let (r, a) = interp::coverage(&mut p);
                ran += r;
                all += a;
                lines += p.text(0).lines().count();
                for w in why {
                    *ends.entry(w).or_insert(0) += 1;
                }
            }
            println!("{ran} of {all} expressions ran ({}%), {lines} lines, panics {ends:?}", ran * 100 / all);
            0
        }
        _ => die(HELP),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Programs repeat exactly from their seed, and the interpreter accepts them.
    #[test]
    fn generator_repeats() {
        parallel(30, 2, |seed| {
            let seed = seed as u64;
            let make = || gen_::program(&mut Rng::new(seed), 12, 3).0;
            let p = make();
            assert_eq!(p, make());
            for i in 0..p.mains.len() {
                assert!(!matches!(interp::run_main(&p, i), interp::End::Invalid(_)));
            }
            true
        });
    }

    #[test]
    fn borrows_returned_from_branches() {
        let work = std::env::temp_dir().join(format!("tovi_fuzz_borrows_{}", std::process::id()));
        let t = Tools::new(PathBuf::new(), work.clone());
        for seed in [695022, 695023] {
            let p = gen_::program(&mut Rng::new(seed), 24, 5).0;
            let src = t.fresh("rs");
            write(&src, p.judge_text());
            t.judge_check(&src).unwrap_or_else(|e| panic!("seed {seed}: {e}"));
        }
        std::fs::remove_dir_all(work).unwrap();
    }

    #[test]
    fn json_check() {
        for good in ["{}", "[]", "[{\"a\": -1.5e3, \"b\": [true, null]}]\n", "{\"a\":\"\\u00e9\\n\"}\n{\"b\":2}\n"] {
            assert!(table::json(good), "{good}");
        }
        for bad in ["", "{", "{a: 1}", "[1,]", "\"\n\"", "{\"a\" 1}", "error: x"] {
            assert!(!table::json(bad), "{bad}");
        }
    }

    /// Of two faults with one name the shell only ever takes the first.
    #[test]
    fn fault_names_are_unique() {
        let names: Vec<_> = include_str!("fake.sh").lines().skip_while(|l| !l.starts_with("case $V")).take_while(|l| *l != "esac").filter_map(|l| l.strip_prefix("  ")?.split_once(") ")).map(|x| x.0).collect();
        assert!(names.len() > 25);
        assert!(names.iter().enumerate().all(|(i, n)| !names[..i].contains(n)), "{names:?}");
    }

    #[test]
    fn table_names_are_unique() {
        for t in [table::valid(), table::invalid()] {
            let mut n: Vec<_> = t.iter().map(|c| &c.name).collect();
            n.sort();
            n.windows(2).for_each(|w| assert_ne!(w[0], w[1]));
        }
    }
}
