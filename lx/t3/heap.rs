use std::process::Command;
use std::time::Instant;
fn main() {
    let mb: usize = std::env::args().nth(1).unwrap().parse().unwrap();
    let mut v = vec![1u8; mb << 20]; let n = v.len(); let mut i = 0; while i < n { v[i] = (i >> 12) as u8; i += 4096; }
    for cwd in [false, true] {
        let t = Instant::now(); let mut touch = 0.0;
        for r in 0..30 { let mut c = Command::new("/bin/true"); if cwd { c.current_dir("/"); } match c.spawn() { Ok(mut k) => { k.wait().unwrap(); } Err(e) => { println!("{e}"); return; } }
            let a = Instant::now(); let mut i = r; while i < n { v[i] = v[i].wrapping_add(1); i += 4096; } touch += a.elapsed().as_secs_f64(); }
        println!("{mb} MB, current_dir {cwd}: {:.2} ms for a start, {:.2} ms to write into the memory afterwards", (t.elapsed().as_secs_f64() - touch) * 1000.0 / 30.0, touch * 1000.0 / 30.0);
    }
    println!("{}", v[4096 % n]);
}
