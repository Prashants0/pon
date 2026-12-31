//! `modules`: random programs of many modules, and what an edit makes of them. What Tovi accepts rustc must
//! accept too, also when some of the modules stand in files of their own, and both programs must print the same. What only Tovi refuses it must call unsupported.
//! Which of several `*` in a circle counts depends in rare cases on the order in which rustc happens to read things: there Tovi may say `ambiguous`, but
//! only once in a thousand programs, and each of them is named, so that no other fault hides among them.
use crate::fuzz::{Options, case_seed};
use crate::trees::Tree;
use crate::util::*;
use std::sync::Mutex;

pub fn main(t: &Tools, o: &Options) -> i32 {
    let failures: Mutex<Vec<String>> = Mutex::default();
    // How many both accept, both refuse, only Tovi refuses but says so or calls ambiguous, and only rustc calls ambiguous.
    let counts = Mutex::new([0usize; 5]);
    parallel(o.cases, o.jobs, |i| {
        let seed = case_seed(o.seed, i);
        let mut r = Rng::new(seed);
        let folder = t.fresh("tree");
        let file = folder.join("main.rs");
        let mut tree = Tree::new(&mut |n| r.below(n), o.functions, &mut |text| { write(&file, text); t.tovi(&["check", "--no-daemon"], &file, 20).ok() });
        if r.chance(50) { tree.place(&mut |n| r.below(n), true) }
        for step in 0..5 {
            let (mut now, mut label) = (tree.clone(), String::from("as it is"));
            if step > 0 { label = (0..1 + r.below(2)).map(|_| now.edit(&mut |n| r.below(n))).collect() }
            write_program(&file, &now.files());
            let ours = t.tovi(&["run", "--no-daemon"], &file, 20);
            let said = ours.err_text();
            let problem = match (said.contains("error["), t.judge_run(&file)) {
                // Calls itself for ever: both die of it, each in its own way, and may lose what they had not written yet.
                (false, Ok(w)) if w.signal == Some(6) && w.err_text().contains("has overflowed its stack") && ours.code == Some(139) && said.contains("signal 11") => { counts.lock().unwrap()[0] += 1; None }
                (false, Ok(w)) => { counts.lock().unwrap()[0] += 1; (w.stdout != ours.stdout || w.code != ours.code).then(|| format!("rustc: {}\n{}\nTovi: {}\n{}{said}", w.status(), w.out_text(), ours.status(), ours.out_text())) }
                // A name that two `use` bring, one of them through a `*`: rustc's rule goes by the order in which it finds them (known.txt, zs18 to zs20).
                (false, Err(e)) if e.contains("error[E0659]") && e.matches("error[").count() == e.matches("error[E0659]").count() => {
                    let c = &mut *counts.lock().unwrap();
                    c[4] += 1;
                    println!("ambiguous only for rustc: seed {seed}, step {step}, {label}");
                    (c[4] > 2 + c.iter().sum::<usize>() / 1000).then(|| format!("Tovi accepts too much that rustc calls ambiguous\n{}", clip(&e, 1500)))
                }
                (false, Err(e)) => Some(format!("Tovi accepts what rustc refuses\n{}", clip(&e, 1500))),
                (true, Err(_)) => { counts.lock().unwrap()[1] += 1; None }
                (true, Ok(_)) if said.contains("error[unsupported]") || said.contains("Tovi wants a `use`") => { counts.lock().unwrap()[2] += 1; None }
                (true, Ok(_)) if said.matches("error[").count() == said.matches("error[ambiguous]").count() => {
                    let c = &mut *counts.lock().unwrap();
                    c[3] += 1;
                    println!("ambiguous only for Tovi: seed {seed}, step {step}, {label}: {}", said.lines().find(|l| l.contains("error[")).unwrap_or(""));
                    (c[3] > 2 + c.iter().sum::<usize>() / 1000).then(|| format!("Tovi calls too much ambiguous that rustc accepts\n{}", clip(&said, 1500)))
                }
                (true, Ok(_)) => Some(format!("Tovi refuses what rustc accepts\n{}", clip(&said, 1500))),
            };
            let Some(problem) = problem else { continue };
            let path = t.failures.join(format!("modules_{seed}_{step}/main.rs"));
            write_program(&path, &now.files());
            eprintln!("--- seed {seed}, {label}\n{}\n{problem}\n", path.display());
            let mut f = failures.lock().unwrap();
            f.push(format!("{}: {}", problem.lines().next().unwrap_or(""), path.display()));
            if f.len() >= o.stop_after { return false }
        }
        let _ = std::fs::remove_dir_all(&folder);
        true
    });
    let (failures, c) = (failures.into_inner().unwrap(), counts.into_inner().unwrap());
    println!("both accept {}, both refuse {}, only Tovi refuses and calls it unsupported {}, or ambiguous {}, only rustc calls ambiguous {} (seed {})", c[0], c[1], c[2], c[3], c[4], o.seed);
    println!("PROBLEMS: {}", failures.len());
    for f in &failures { println!("  {f}") }
    !failures.is_empty() as i32
}
