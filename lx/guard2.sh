#!/bin/bash
# guard2.sh PON: a compiler built on systems with an older C library, and a background process that may not use pidfd_open.
PON=$(realpath $1); W=$(mktemp -d /tmp/lxh.XXXX); chmod 755 $W; cd $W; U=$(id -u); unset XDG_RUNTIME_DIR; R=$GITHUB_WORKSPACE
cat > stat.rs <<'X'
fn main() { println!("{:?}", std::fs::metadata("/etc/passwd").map(|m| m.is_file())); }
X
cat > hyp.rs <<'X'
fn main() { let x: f64 = std::env::args().count() as f64; println!("{} {}", x.hypot(2.0), x.exp()); }
X
cat > proc.rs <<'X'
fn main() { println!("{:?}", std::process::Command::new("true").current_dir("/").status()); }
X
cat > sleep.rs <<'X'
use std::io::Write;
fn main() { println!("up {}", std::process::id()); std::io::stdout().flush().unwrap(); std::thread::sleep(std::time::Duration::from_secs(8)); println!("woke"); }
X
cat > ign.rs <<'X'
fn main() { print!("{}", std::fs::read_to_string("/proc/self/status").unwrap().lines().filter(|l| l.starts_with("SigIgn") || l.starts_with("SigBlk")).map(|l| format!("{l}\n")).collect::<String>()); }
X
echo 'fn main() { println!("hello"); }' > hello.rs
echo "=== signals that were ignored"; rustc ign.rs -o ign.r; $PON build ign.rs -o ign; for c in ./ign.r ./ign "$PON run ign.rs" "$PON run --no-daemon ign.rs"; do echo "$c"; (trap '' HUP INT RTMAX; $c); done
echo "=== strip and tools"; $PON build hello.rs -o hello; cp hello hs; strip hs; echo "strip $?"; ./hs; echo $?; ldd hello; perf --version 2>&1 | head -1; gdb -batch -ex run ./hello 2>&1 | tail -3; valgrind --version 2>&1 | head -1; setarch -R ./hello; LD_BIND_NOW=1 ./hello; LD_DEBUG=statistics ./hello 2>&1 | tail -3
echo "=== may not use pidfd_open: a client that leaves, a second one, tests"
sudo systemd-run -q --pipe --wait --uid=$U -p WorkingDirectory=$W -p SystemCallErrorNumber=EPERM -p "SystemCallFilter=~pidfd_open" timeout 60 bash -c "export PON_SOCKET_DIR=$W/s; mkdir -m 700 $W/s; $PON run hello.rs; timeout -s INT 1 $PON run sleep.rs; echo left \$?; ps -ef | grep -c '[_]_standby'; S=\$(date +%s%N); $PON check hello.rs; echo \"check took \$(( (\$(date +%s%N) - S) / 1000000 )) ms\"; S=\$(date +%s%N); $PON run hello.rs; echo \"run took \$(( (\$(date +%s%N) - S) / 1000000 )) ms\"; $PON stop"
echo "=== the same with pidfd_open"; export PON_SOCKET_DIR=$W/s; $PON run hello.rs; timeout -s INT 1 $PON run sleep.rs; echo left $?; S=$(date +%s%N); $PON check hello.rs; echo "check took $(( ($(date +%s%N) - S) / 1000000 )) ms"; $PON stop; unset PON_SOCKET_DIR
echo "=== built on older systems"; for i in debian:11 almalinux:8 almalinux:9; do echo "--- $i"; timeout 500 docker run --rm -v $R:/src:ro -v $HOME/.rustup:/rustup:ro -v $W:/box -w /box -e RUSTUP_HOME=/rustup -e CARGO_HOME=/tmp/cargo -e CARGO_TARGET_DIR=/tmp/t $i sh -c '
(command -v apt-get > /dev/null && { apt-get update; apt-get install -y gcc libc6-dev; } || dnf install -y gcc) > /tmp/inst 2>&1 || tail -3 /tmp/inst
export PATH=$(ls -d /rustup/toolchains/1.100.1*/bin | head -1):$PATH; cargo build --release --manifest-path /src/Cargo.toml -p pon > /tmp/log 2>&1 || tail -20 /tmp/log
P=/tmp/t/release/pon; for p in hello stat hyp proc; do echo "$p: run"; $P run --no-daemon $p.rs; $P run $p.rs; echo "build, then the file itself"; $P build $p.rs -o /tmp/$p; /tmp/$p; echo $?; rustc -Awarnings $p.rs -o /tmp/r; echo "with rustc"; /tmp/r; done' 2>&1 | grep -v 'Unable to find\|Pull\|Digest\|Status\|Waiting\|Verifying\|Download'; done
