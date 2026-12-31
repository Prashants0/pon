//! `bench`: how long builds take, how long one edit takes to show a result, and how fast
//! the finished programs run. One thing at a time, so no measurement disturbs another.
use crate::util::*;
use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

pub struct Options {
    pub functions: usize,
    /// Repeats for slow tools; quick ones get more.
    pub repeats: usize,
    /// `build`, `edit` or `run`; empty for all.
    pub only: String,
    /// Names for the running times; empty for all.
    pub programs: Vec<String>,
    pub zig: bool,
    pub tovi: bool,
}

unsafe extern "C" {
    fn getloadavg(out: *mut f64, n: i32) -> i32;
}

/// The same program in four languages: many small functions called one after another.
/// Changing `xor[i]` is an edit to one function.
struct Many {
    xor: Vec<u32>,
}

impl Many {
    fn new(n: usize) -> Many {
        Many { xor: (0..n).map(|i| (i * 7 + 3) as u32).collect() }
    }
    fn each(&self, f: impl Fn(usize, u32, usize, usize) -> String) -> String {
        self.xor.iter().enumerate().map(|(i, &a)| f(i, a, i * 13 + 5, i % 29 + 2) + "\n").collect()
    }
    fn calls(&self, u: &str) -> String {
        (0..self.xor.len()).map(|i| format!("v=fn_{i}(v,{i}{u});")).collect::<Vec<_>>().join("\n")
    }
    fn rust(&self, start: &str) -> String {
        let fns = self.each(|i, a, b, k| {
            format!(
                "#[inline(never)] fn fn_{i}(x: u32, y: u32) -> u32 {{\n  let mut s: u32 = x ^ {a}; let mut i: u32 = 0;\n  while i < {k} {{\n    \
                 if (s & 1) == 0 {{ s = s.wrapping_mul(3).wrapping_add(y); }} else {{ s = (s >> 1) ^ {b}; }}\n    i += 1;\n  }}\n  s.wrapping_add(y)\n}}"
            )
        });
        format!("{fns}fn main(){{{start}{}\nprintln!(\"{{}}\",v);}}\n", self.calls(""))
    }
    fn c(&self) -> String {
        let fns = self.each(|i, a, b, k| {
            format!(
                "__attribute__((noinline)) static uint32_t fn_{i}(uint32_t x, uint32_t y) {{\n  uint32_t s = x ^ {a}u; uint32_t i = 0;\n  while (i < {k}u) {{\n    \
                 if ((s & 1u) == 0u) {{ s = s * 3u + y; }} else {{ s = (s >> 1) ^ {b}u; }}\n    i += 1u;\n  }}\n  return s + y;\n}}"
            )
        });
        format!("#include <stdint.h>\n#include <stdio.h>\n{fns}int main(int argc,char**argv){{uint32_t v=(uint32_t)argc;{}\nprintf(\"%u\\n\",v);return 0;}}\n", self.calls("u"))
    }
    fn zig(&self) -> String {
        let fns = self.each(|i, a, b, k| {
            format!(
                "noinline fn fn_{i}(x: u32, y: u32) u32 {{\n  var s: u32 = x ^ {a}; var i: u32 = 0;\n  while (i < {k}) {{\n    \
                 if ((s & 1) == 0) {{ s = s *% 3 +% y; }} else {{ s = (s >> 1) ^ {b}; }}\n    i += 1;\n  }}\n  return s +% y;\n}}"
            )
        });
        format!(
            "const std = @import(\"std\");\n{fns}extern \"c\" fn printf([*:0]const u8, ...) c_int;\nvar seed: u32 = 1;\n\
             pub fn main() void {{ var v: u32 = @as(*volatile u32, &seed).*;{}\n_ = printf(\"%u\\n\", v); }}\n",
            self.calls("")
        )
    }
    /// What every version must print.
    fn answer(&self) -> String {
        let mut v = 1u32;
        for (i, &a) in self.xor.iter().enumerate() {
            let (y, b) = (i as u32, (i * 13 + 5) as u32);
            let mut s = v ^ a;
            for _ in 0..i % 29 + 2 {
                s = if s & 1 == 0 { s.wrapping_mul(3).wrapping_add(y) } else { (s >> 1) ^ b };
            }
            v = s.wrapping_add(y);
        }
        format!("{v}\n")
    }
    /// Change one function to something it never was before.
    fn edit(&mut self, step: usize) {
        let i = (step * 997 + 13) % self.xor.len();
        self.xor[i] = 1_000_000 + step as u32 * 31;
    }
}

struct Row {
    name: String,
    /// Seconds, sorted; or what went wrong.
    times: Result<Vec<f64>, String>,
}

impl Row {
    fn median(&self) -> Option<f64> {
        self.times.as_ref().ok().map(|t| t[t.len() / 2])
    }
}

/// `warm` runs that do not count, then `n` that do.
fn row(name: &str, warm: usize, n: usize, mut f: impl FnMut() -> Result<f64, String>) -> Row {
    let mut v = vec![];
    for i in 0..warm + n {
        match f() {
            Ok(_) if i < warm => {}
            Ok(t) => v.push(t),
            Err(e) => return Row { name: name.into(), times: Err(e) },
        }
    }
    v.sort_by(f64::total_cmp);
    Row { name: name.into(), times: Ok(v) }
}

fn table(title: &str, rows: &[Row]) {
    println!("\n{title}\n  {:<44} {:>10} {:>10} {:>10}  runs  against Tovi", "", "median ms", "fastest", "slowest");
    let base = rows.first().filter(|r| r.name.starts_with("tovi")).and_then(Row::median);
    for r in rows {
        match &r.times {
            Err(e) => println!("  {:<44} FAILED: {}", r.name, clip(e.trim(), 200)),
            Ok(t) => {
                let m = r.median().unwrap();
                let ratio = base.map_or(String::new(), |b| format!("{:.1}x", m / b));
                println!("  {:<44} {:>10.1} {:>10.1} {:>10.1}  {:>4}  {ratio:>8}", r.name, m * 1e3, t[0] * 1e3, t[t.len() - 1] * 1e3, t.len());
            }
        }
    }
}

struct Bench<'a> {
    t: &'a Tools,
    o: &'a Options,
    dir: PathBuf,
}

impl Bench<'_> {
    fn exec(&self, cmd: &mut Command) -> Result<Out, String> {
        let o = self.t.exec(cmd, 60);
        if o.ok() { Ok(o) } else { Err(format!("{}: {}", o.status(), first_error(&o.err_text()))) }
    }
    fn expect(&self, o: &Out, want: &str) -> Result<(), String> {
        if o.out_text() == want { Ok(()) } else { Err(format!("printed {:?} instead of {want:?}", clip(&o.out_text(), 40))) }
    }
    fn path(&self, name: &str) -> PathBuf {
        self.dir.join(name)
    }
    fn rustc(&self, src: &Path, bin: &Path, flags: &[&str]) -> Command {
        let mut c = Command::new(&self.t.rustc);
        c.args(["--edition=2024", "--crate-name=bench", "-Awarnings"]).args(flags).arg("-o").arg(bin).arg(src);
        c
    }
    fn clang(&self, src: &Path, bin: &Path, level: &str) -> Command {
        let mut c = Command::new("clang");
        // Without this clang joins `a * b + c` into one rounding, and prints other digits.
        c.arg(level).arg("-ffp-contract=off").arg(src).arg("-o").arg(bin);
        if cfg!(target_os = "linux") {
            c.arg("-lm");
        }
        c
    }
    fn tovi_build(&self, src: &Path, bin: &Path) -> Command {
        let mut c = Command::new(&self.t.tovi);
        c.arg("build").arg(src).arg("-o").arg(bin).arg("--no-daemon");
        c
    }

    fn tovi_release(&self, src: &Path, bin: &Path) -> Command {
        let mut c = self.tovi_build(src, bin);
        c.arg("--release");
        c
    }

    fn builds(&self, step: &mut usize) {
        let mut m = Many::new(self.o.functions);
        println!("\n{} functions; Tovi source {} lines", self.o.functions, m.rust("").lines().count());
        // The first use of each tool brings its own files into memory and does not count. Every
        // build sees a source with one new number, so no cache can answer.
        let mut full = |name: &str, warm: usize, n: usize, file: &str, text: &dyn Fn(&Many) -> String, before: &dyn Fn(), cmd: &dyn Fn(&Path, &Path) -> Command| {
            let (src, bin) = (self.path(file), self.path("out"));
            let r = row(name, warm, n, || {
                *step += 1;
                m.edit(*step);
                write(&src, text(&m));
                before();
                let _ = std::fs::remove_file(&bin);
                self.exec(&mut cmd(&src, &bin)).map(|o| o.secs)
            });
            if r.times.is_err() {
                return r;
            }
            let ran = self.exec(&mut Command::new(&bin)).and_then(|o| self.expect(&o, &m.answer()));
            Row { times: r.times.and_then(|t| ran.map(|()| t)), ..r }
        };
        let n = self.o.repeats;
        let none = || {};
        let rust = |m: &Many| m.rust("let mut v:u32=std::env::args().count() as u32;");
        let tovi = |m: &Many| m.rust("let mut v: u32 = 1;");
        let c = |m: &Many| m.c();
        let mut rows = vec![];
        if self.o.tovi {
            rows.push(full("tovi build --no-daemon", 1, n * 5, "many.tovi", &tovi, &none, &|s, b| self.tovi_build(s, b)));
        }
        if self.o.tovi {
            rows.push(full("tovi build --release --no-daemon", 1, n * 5, "many.tovi", &tovi, &none, &|s, b| self.tovi_release(s, b)));
        }
        rows.push(full("clang -O0", 1, n + 2, "many.c", &c, &none, &|s, b| self.clang(s, b, "-O0")));
        rows.push(full("clang -O2", 0, n, "many.c", &c, &none, &|s, b| self.clang(s, b, "-O2")));
        rows.push(full("rustc debug", 1, n, "many.rs", &rust, &none, &|s, b| self.rustc(s, b, &[])));
        rows.push(full("rustc -O", 0, n, "many.rs", &rust, &none, &|s, b| self.rustc(s, b, &["-O"])));
        if self.o.zig {
            let (local, global) = (self.path("zig_local"), self.path("zig_global"));
            let clear = || drop(std::fs::remove_dir_all(&local));
            rows.push(full("zig Debug", 1, n, "many.zig", &|m| m.zig(), &clear, &|s, b| {
                let mut c = Command::new("zig");
                c.arg("build-exe").arg(s).arg("-lc").arg("--cache-dir").arg(&local).arg("--global-cache-dir").arg(&global);
                c.arg(format!("-femit-bin={}", b.display())).current_dir(&self.dir);
                c
            }));
        }
        table("Full build, source to program on disk", &rows);
    }

    /// Edit one function, then build and run until the answer is out.
    fn edits(&self, step: &mut usize) {
        let n = self.o.repeats;
        let mut m = Many::new(self.o.functions);
        let mut edit = |name: &str, n: usize, file: &str, text: &dyn Fn(&Many) -> String, go: &dyn Fn(&Path) -> Result<(Out, f64), String>| {
            let src = self.path(file);
            write(&src, text(&m));
            // Fill the background process or the incremental cache.
            for _ in 0..2 {
                if let Err(e) = go(&src) {
                    return Row { name: name.into(), times: Err(e) };
                }
            }
            row(name, 0, n, || {
                *step += 1;
                m.edit(*step);
                write(&src, text(&m));
                let (o, secs) = go(&src)?;
                self.expect(&o, &m.answer()).map(|()| secs)
            })
        };
        // Time of the build alone, for the tools that need a second step.
        let built = RefCell::new(vec![]);
        let then_run = |mut c: Command, bin: &Path| {
            let a = self.exec(&mut c)?;
            let b = self.exec(&mut Command::new(bin))?;
            let secs = a.secs + b.secs;
            built.borrow_mut().push(a.secs);
            Ok((b, secs))
        };
        let build_only = |name: &str| {
            let mut v: Vec<f64> = built.take().into_iter().skip(2).collect();
            v.sort_by(f64::total_cmp);
            Row { name: name.into(), times: if v.is_empty() { Err("nothing measured".into()) } else { Ok(v) } }
        };
        let mut rows = vec![];
        if self.o.tovi {
            self.t.tovi_stop();
            rows.push(edit("tovi run (background process)", n * 7, "edit.tovi", &|m| m.rust("let mut v: u32 = 1;"), &|s| {
                let o = self.exec(Command::new(&self.t.tovi).arg("run").arg(s))?;
                let secs = o.secs;
                Ok((o, secs))
            }));
            self.t.tovi_stop();
        }
        let cache = self.path("rust_incremental");
        let _ = std::fs::remove_dir_all(&cache);
        let flag = format!("-Cincremental={}", cache.display());
        rows.push(edit("rustc debug -C incremental, run", n + 1, "edit.rs", &|m| m.rust("let mut v:u32=std::env::args().count() as u32;"), &|s| {
            let bin = self.path("edit_rs");
            let _ = std::fs::remove_file(&bin);
            then_run(self.rustc(s, &bin, &[&flag]), &bin)
        }));
        rows.push(build_only("    the build alone"));
        rows.push(edit("clang -O0, run", n + 2, "edit.c", &|m| m.c(), &|s| {
            let bin = self.path("edit_c");
            let _ = std::fs::remove_file(&bin);
            then_run(self.clang(s, &bin, "-O0"), &bin)
        }));
        rows.push(build_only("    the build alone"));
        table("One function edited, until the program has printed its answer", &rows);
        println!("  (macOS checks every new program file when it first starts. That is most of the gap between the two rows of a tool.)");
    }

    fn runs(&self) {
        let programs = [
            ("collatz", include_str!("../bench/collatz.tovi"), include_str!("../bench/collatz.c")),
            ("primes", include_str!("../bench/primes.tovi"), include_str!("../bench/primes.c")),
            ("mix", include_str!("../bench/mix.tovi"), include_str!("../bench/mix.c")),
            ("fib", include_str!("../bench/fib.tovi"), include_str!("../bench/fib.c")),
            ("gcd", include_str!("../bench/gcd.tovi"), include_str!("../bench/gcd.c")),
            ("mandel", include_str!("../bench/mandel.tovi"), include_str!("../bench/mandel.c")),
            ("nbody", include_str!("../bench/nbody.tovi"), include_str!("../bench/nbody.c")),
            ("matmul", include_str!("../bench/matmul.tovi"), include_str!("../bench/matmul.c")),
            ("widen", include_str!("../bench/widen.tovi"), include_str!("../bench/widen.c")),
            ("threshold", include_str!("../bench/threshold.tovi"), include_str!("../bench/threshold.c")),
            ("addrows", include_str!("../bench/addrows.tovi"), include_str!("../bench/addrows.c")),
            ("sieve", include_str!("../bench/sieve.tovi"), include_str!("../bench/sieve.c")),
            ("sort", include_str!("../bench/sort.tovi"), include_str!("../bench/sort.c")),
            ("bytes", include_str!("../bench/bytes.tovi"), include_str!("../bench/bytes.c")),
            ("vec3", include_str!("../bench/vec3.tovi"), include_str!("../bench/vec3.c")),
            ("push", include_str!("../bench/push.tovi"), include_str!("../bench/push.c")),
            ("flags", include_str!("../bench/flags.tovi"), include_str!("../bench/flags.c")),
            ("text", include_str!("../bench/text.tovi"), include_str!("../bench/text.c")),
            ("words", include_str!("../bench/words.tovi"), include_str!("../bench/words.c")),
            ("rows", include_str!("../bench/rows.tovi"), include_str!("../bench/rows.c")),
            ("order", include_str!("../bench/order.tovi"), include_str!("../bench/order.c")),
            ("machine", include_str!("../bench/machine.tovi"), include_str!("../bench/machine.c")),
            ("formula", include_str!("../bench/formula.tovi"), include_str!("../bench/formula.c")),
            ("scanner", include_str!("../bench/scanner.tovi"), include_str!("../bench/scanner.c")),
            ("stack", include_str!("../bench/stack.tovi"), include_str!("../bench/stack.c")),
            ("keywords", include_str!("../bench/keywords.tovi"), include_str!("../bench/keywords.c")),
            ("report", include_str!("../bench/report.tovi"), include_str!("../bench/report.c")),
        ];
        let known = programs.map(|p| p.0);
        if let Some(x) = self.o.programs.iter().find(|x| !known.contains(&x.as_str())) {
            die(&format!("no program {x:?}; there are {}", known.join(", ")));
        }
        let checked = ["-O", "-Coverflow-checks=on"];
        let names = ["tovi", "tovi --release", "rustc debug", "rustc -O +checks", "rustc -O", "clang -O0", "clang -O2"];
        println!("\nRunning time, median ms (fastest-slowest). tovi, rustc debug and +checks panic on overflow; the others do not. rustc debug and clang -O0 run once.");
        println!("  {:<9}{}", "", names.map(|n| format!("{n:>19}")).concat());
        // Sum of logarithms, for the average ratio to `clang -O2`.
        let mut logs = [(0.0f64, 0); 7];
        let mut problems = vec![];
        for (name, tovi, c) in programs.into_iter().filter(|p| self.o.programs.is_empty() || self.o.programs.iter().any(|x| x == p.0)) {
            let (sp, sr, sc) = (self.path(&format!("{name}.tovi")), self.path(&format!("{name}.rs")), self.path(&format!("{name}.c")));
            write(&sp, tovi);
            write(&sr, tovi);
            write(&sc, c);
            let mut want: Option<Vec<u8>> = None;
            let mut medians = [None; 7];
            let mut cells = vec![];
            // clang -O2 first: its output is what the others are compared with.
            for k in [6, 0, 1, 2, 3, 4, 5] {
                let bin = self.path(&format!("{name}_{k}"));
                let mut build = match k {
                    0 | 1 if !self.o.tovi => {
                        cells.push((k, "-".to_string()));
                        continue;
                    }
                    0 => self.tovi_build(&sp, &bin),
                    1 => self.tovi_release(&sp, &bin),
                    2 => self.rustc(&sr, &bin, &[]),
                    3 => self.rustc(&sr, &bin, &checked),
                    4 => self.rustc(&sr, &bin, &["-O"]),
                    5 => self.clang(&sc, &bin, "-O0"),
                    _ => self.clang(&sc, &bin, "-O2"),
                };
                let _ = std::fs::remove_file(&bin);
                let r = self.exec(&mut build).and_then(|_| {
                    // Let macOS check the new file before the clock starts.
                    run(&mut Command::new(&bin), Duration::from_millis(400), &self.t.tmp());
                    // The slow ones are only there for scale.
                    let repeats = if matches!(k, 2 | 5) { 1 } else { self.o.repeats };
                    row(names[k], 0, repeats, || {
                        let o = self.exec(&mut Command::new(&bin))?;
                        if want.get_or_insert_with(|| o.stdout.clone()) != &o.stdout {
                            return Err("different output".into());
                        }
                        Ok(o.secs)
                    })
                    .times
                });
                cells.push((k, match r {
                    Ok(t) => {
                        let m = t[t.len() / 2];
                        medians[k] = Some(m);
                        format!("{:.0} ({:.0}-{:.0})", m * 1e3, t[0] * 1e3, t[t.len() - 1] * 1e3)
                    }
                    Err(e) => {
                        problems.push(format!("{name}, {}: {e}", names[k]));
                        "FAILED".into()
                    }
                }));
            }
            cells.sort();
            println!("  {name:<9}{}", cells.iter().map(|c| format!("{:>19}", c.1)).collect::<String>());
            for k in 0..7 {
                if let (Some(a), Some(b)) = (medians[k], medians[6]) {
                    logs[k] = (logs[k].0 + (a / b).ln(), logs[k].1 + 1);
                }
            }
        }
        let mean = logs.map(|(s, n)| if n == 0 { format!("{:>19}", "-") } else { format!("{:>19}", format!("{:.2}x", (s / n as f64).exp())) });
        println!("  {:<9}{}", "vs C -O2", mean.concat());
        println!("  (last line: geometric mean of the time compared with clang -O2{})", if problems.is_empty() { "; all outputs identical" } else { "" });
        for p in problems {
            println!("  PROBLEM {p}");
        }
    }
}

/// Load, and how idle the processor is over one second.
fn machine(t: &Tools) -> (f64, Option<f64>) {
    let mut l = [0.0; 3];
    unsafe { getloadavg(l.as_mut_ptr(), 3) };
    if !cfg!(target_os = "macos") {
        return (l[0], None);
    }
    let o = t.exec(Command::new("top").args(["-l", "2", "-n", "0", "-s", "1"]), 20);
    let text = o.out_text();
    let idle = text.lines().rfind(|l| l.starts_with("CPU usage")).and_then(|l| l.split(", ").last()?.split('%').next()?.trim().parse().ok());
    (l[0], idle)
}

pub fn main(t: &Tools, o: &Options) -> i32 {
    let start = Instant::now();
    let b = Bench { t, o, dir: t.work.join("bench") };
    std::fs::create_dir_all(&b.dir).unwrap_or_else(|e| die(&e.to_string()));
    let state = |when: &str| {
        let (load, idle) = machine(t);
        println!("{when}: load {load:.1}, processor {} idle", idle.map_or("?".into(), |i| format!("{i:.0}%")));
        if load > 2.5 || idle.is_some_and(|i| i < 85.0) {
            println!("WARNING: the machine is busy. Do not trust or record these numbers.");
        }
    };
    state("Before");
    let mut step = 0;
    let want = |k: &str| o.only.is_empty() || o.only.split(',').any(|x| x == k);
    if want("build") {
        b.builds(&mut step);
    }
    if want("edit") {
        b.edits(&mut step);
    }
    if want("run") {
        b.runs();
    }
    println!();
    // The load average still remembers our own work, so only idleness counts here.
    let (_, idle) = machine(t);
    if idle.is_some_and(|i| i < 85.0) {
        println!("WARNING: something else is using the processor now ({:.0}% idle). Do not trust or record these numbers.", idle.unwrap());
    }
    println!("Took {:.0} s. rustc runs without debug information; Cargo's default would be slower.", start.elapsed().as_secs_f64());
    0
}
