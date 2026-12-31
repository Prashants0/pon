//! Times this crate and the operating system costs around it.
//! cargo run --release -p tovi_link --example speed
#[path = "../tests/common/mod.rs"]
mod common;
use common::*;
use tovi_link::{macho, sha256, wait, Exit, Image, Stdio};
use std::fs;
use std::hint::black_box;
use std::os::fd::AsRawFd;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::process::Command;
use std::time::Instant;

/// Run `f` `n` times; print the fastest, median and 90th percentile.
fn time(what: &str, n: usize, mut f: impl FnMut(usize)) {
    let mut us: Vec<f64> = (0..n)
        .map(|i| {
            let t = Instant::now();
            f(i);
            t.elapsed().as_secs_f64() * 1e6
        })
        .collect();
    us.sort_by(f64::total_cmp);
    println!("{what:<58} {:>9.1} {:>9.1} {:>9.1}", us[0], us[n / 2], us[n * 9 / 10]);
}

fn main() {
    let null = fs::OpenOptions::new().read(true).write(true).open("/dev/null").unwrap();
    let fd = null.as_raw_fd();
    let run = |image: &Image| wait(image.spawn(Stdio { stdin: fd, stdout: fd, stderr: fd }, Path::new("/")).unwrap()).unwrap();

    let big = large(3000, 85);
    let p = big.program();
    let words: usize = big.funcs.iter().map(|f| f.code.arm64().len()).sum();
    let relocs: usize = big.funcs.iter().map(|f| f.relocs.len()).sum();
    let file = macho(&p).unwrap();
    println!("3000 functions, {} KB of code, {relocs} relocations, {} KB file\n", words * 4 / 1024, file.len() / 1024);
    println!("{:<58} {:>9} {:>9} {:>9}", "microseconds", "fastest", "median", "90%");

    time("Image::load, and drop", 1000, |_| drop(black_box(Image::load(&p).unwrap())));
    time("macho", 1000, |_| drop(black_box(macho(&p).unwrap())));
    let mut hashes = vec![0; file.len().div_ceil(4096) * 32];
    time("  of which hashing the pages", 1000, |_| sha256::hash_pages(&file, 4096, black_box(&mut hashes)));
    time("  the same bytes as one digest", 200, |_| {
        black_box(sha256::digest(&file));
    });
    time("  the same bytes without SHA-2 instructions", 50, |_| {
        black_box(sha256::digest_portable(&file));
    });

    println!();
    let tiny = Owned::new(start(), vec![Asm::new().op(RET).done()]);
    let tiny_image = Image::load(&tiny.program()).unwrap();
    let big_image = Image::load(&p).unwrap();
    unsafe extern "C" {
        fn fork() -> i32;
        fn _exit(code: i32) -> !;
    }
    // SAFETY: this process has one thread.
    time("bare fork, _exit, wait: what the system alone takes", 1000, |_| match unsafe { fork() } {
        0 => unsafe { _exit(0) },
        pid => assert_eq!(wait(pid), Ok(Exit::Code(0))),
    });
    time("fork, exit, wait: trivial image", 1000, |_| assert_eq!(run(&tiny_image), Exit::Code(0)));
    time("fork, exit, wait: 3000 functions, all called", 500, |_| assert_eq!(run(&big_image), Exit::Code(0)));
    time("load, fork, exit, wait, drop: 3000 functions", 500, |_| {
        run(&Image::load(&p).unwrap());
    });
    for mb in [100, 1000] {
        let heap = vec![1u8; mb << 20];
        time(&format!("fork, exit, wait: trivial, parent using {mb} MB"), 200, |_| {
            run(&tiny_image);
        });
        drop(black_box(heap));
    }
    let crash = Owned::new(start(), vec![Asm::new().op(BRK).done()]);
    let crash = Image::load(&crash.program()).unwrap();
    time("fork, crash, wait", 10, |_| assert_eq!(run(&crash), Exit::Signal(5)));

    println!();
    let dir = std::env::current_exe().unwrap().with_file_name("speed-files");
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir(&dir).unwrap();
    let write = |name: String, bytes: &[u8]| {
        let path = dir.join(name);
        fs::write(&path, bytes).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
        path
    };
    let exec = |path: &Path| assert!(Command::new(path).stdin(null.try_clone().unwrap()).stdout(null.try_clone().unwrap()).status().unwrap().success());
    time("write the 3000-function file, chmod", 100, |i| drop(write(format!("w{i}"), &file)));

    for (name, base) in [("trivial", 1), ("3000-function", 3000)] {
        // A different main each time, so that no file was ever seen before.
        let salt = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
        let fresh: Vec<_> = (0..20)
            .map(|i| {
                let mut p = if base == 1 { Owned::new(start(), vec![Asm::new().op(RET).done()]) } else { large(base, 85) };
                p.files = vec![format!("{salt}-{i}.tovi")];
                write(format!("{name}-{i}"), &macho(&p.program()).unwrap())
            })
            .collect();
        time(&format!("exec {name} file: first run"), 20, |i| exec(&fresh[i]));
        time(&format!("exec {name} file: second run"), 20, |i| exec(&fresh[i]));
        let bytes = fs::read(&fresh[0]).unwrap();
        let copies: Vec<_> = (0..20).map(|i| write(format!("{name}-copy-{i}"), &bytes)).collect();
        time(&format!("exec {name} file: first run of an identical copy"), 20, |i| exec(&copies[i]));
        time(&format!("exec {name} file: many runs"), 200, |_| exec(&fresh[0]));
    }
    time("exec /usr/bin/true", 200, |_| exec(Path::new("/usr/bin/true")));
    fs::remove_dir_all(&dir).unwrap();
}
