#!/bin/bash
# lyold.sh IMAGE: compiler and rustc on a system with an older C library.
R=$PWD; W=$(mktemp -d /tmp/lyo.XXXX); chmod 777 $W; cd $W
p() { echo "$2" > $1.rs; }
p hello 'fn main() { println!("hello"); } #[test] fn t() {}'
p stat 'fn main() { println!("{:?} {}", std::fs::metadata("/etc/passwd").map(|m| m.is_file()), std::path::Path::new("/etc").is_dir()); } #[test] fn t() { assert!(std::path::Path::new("/etc").exists()); }'
p exp64 'fn main() { let x = std::env::args().count() as f64; println!("{} {} {} {}", x.exp(), (x + 1.0).ln(), x.powf(2.5), x.log2()); } #[test] fn t() { assert!(2f64.powf(0.5) > 1.0); }'
p exp32 'fn main() { let x = std::env::args().count() as f32; println!("{} {} {}", x.exp(), (x + 1.0).ln(), x.powf(2.5)); } #[test] fn t() { let x = std::env::args().count() as f32; assert!(x.exp() > 1.0); }'
p hyp 'fn main() { let x = std::env::args().count() as f64; println!("{} {} {}", x.hypot(2.0), x.sin(), (x + 8.0).cbrt()); } #[test] fn t() {}'
p dead 'fn main() { let x = std::env::args().count() as f64; if x > 5.0 { println!("{}", x.exp()); } println!("not used"); } #[test] fn t() {}'
p cwd 'use std::process::Command; fn main() { println!("{:?}", Command::new("pwd").current_dir("/etc").output().map(|o| o.stdout)); } #[test] fn t() {}'
p cwddead 'use std::process::Command; fn main() { let mut c = Command::new("pwd"); if std::env::args().count() > 5 { c.current_dir("/etc"); } println!("{:?}", c.status().map(|s| s.code())); } #[test] fn t() {}'
p thr 'use std::sync::mpsc; fn main() { let (a, b) = mpsc::channel(); let h = std::thread::spawn(move || a.send(5).unwrap()); println!("{}", b.recv().unwrap()); h.join().unwrap(); } #[test] fn t() {}'
p rel 'fn main() { let m = std::fs::read_dir("/etc").unwrap().count() > 3; println!("{m} {:?}", std::env::current_dir().is_ok()); } #[test] fn t() {}'
timeout 1300 docker run --rm -v $R:/src:ro -v $HOME/.rustup:/rustup:ro -v $W:/box -w /box -e RUSTUP_HOME=/rustup -e CARGO_HOME=/tmp/cargo -e CARGO_TARGET_DIR=/tmp/t $1 sh -c '
command -v cc > /dev/null || { dnf install -y gcc || yum install -y gcc; } > /tmp/inst 2>&1; export PATH=$(ls -d /rustup/toolchains/1.100.1*/bin | head -1):$PATH; ldd --version | head -1; cargo build --release --manifest-path /src/Cargo.toml -p pon > /tmp/log 2>&1 || tail -8 /tmp/log
P=/tmp/t/release/pon; for f in *.rs; do echo "=== $f"; rustc -Awarnings $f -o /tmp/r; echo "rustc: $(/tmp/r 2>&1) -> $?"
echo "run: $($P run $f 2>&1) -> $?"; echo "run --release: $($P run --release $f 2>&1) -> $?"; echo "run --no-daemon: $($P run --no-daemon $f 2>&1) -> $?"; echo "test: $($P test $f 2>&1 | tail -2 | tr "\n" " ")"; echo "build: $($P build $f -o /tmp/b 2>&1) $(/tmp/b 2>&1) -> $?"; echo "build --release: $($P build --release $f -o /tmp/c 2>&1) $(/tmp/c 2>&1) -> $?"; done; $P stop'
