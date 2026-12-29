// Fault (High): starting a program with `current_dir` copies the page tables of the whole process (fork); the more memory in use, the slower.
// Place: crates/pon_front/src/sys_linux.pon:589 sys_fork_spawn, called for every `current_dir` in sys_spawn (line 742); 95027e09 had no such cost.
// Cure: do as rustc does: use posix_spawn_file_actions_addchdir_np where the C library has it (a weak symbol, STB_WEAK and VER_FLG_WEAK,
//       is 0 on glibc < 2.29) and fork only where it is missing.
// How to see it: on Linux, `pon build --release lz01.rs -o a && ./a 1024` beside rustc -O.
// Expected (rustc -O, 1024 MB): 0.65 ms for a start, 3 ms to write into the memory afterwards.
// With strict memory accounting (vm.overcommit_memory=2, many servers) and 7000 of 16000 MB in use the start even fails:
// "Cannot allocate memory (os error 12)"; rustc and 95027e09 start the program.
// Got: 25.65 ms for a start, 118 ms to write into the memory afterwards (6000 MB: 98 ms and 685 ms; 16 MB: 1.56 instead of 0.54 ms).
use std::process::Command;
use std::time::Instant;
fn main() {
    let mb: usize = std::env::args().nth(1).map(|s| s.parse().unwrap()).unwrap_or(1024);
    let mut v = vec![1u8; mb << 20];
    let n = v.len();
    let mut i = 0;
    while i < n { v[i] = 2; i += 4096; }
    for cwd in [false, true] {
        let (mut start, mut write) = (0.0, 0.0);
        for r in 0..20 {
            let t = Instant::now();
            let mut c = Command::new("/bin/true");
            if cwd { c.current_dir("/"); }
            match c.status() { Ok(_) => {} Err(e) => { println!("current_dir {cwd}: {e}"); break; } }
            start += t.elapsed().as_secs_f64();
            let t = Instant::now();
            let mut i = r;
            while i < n { v[i] = v[i].wrapping_add(1); i += 4096; }
            write += t.elapsed().as_secs_f64();
        }
        println!("{mb} MB, current_dir {cwd}: {:.2} ms for a start, {:.2} ms to write afterwards", start * 50.0, write * 50.0);
    }
}
