#!/bin/bash
# guard3.sh PON: more about the background process, a full disk, two users at once, and a compiler replaced while it runs.
P0=$(realpath $1); W=$(mktemp -d /tmp/lxi.XXXX); chmod 755 $W; cp $P0 $W/pon; PON=$W/pon; cd $W; U=$(id -u); unset XDG_RUNTIME_DIR; R=$GITHUB_WORKSPACE
echo 'fn main() { println!("hello"); }' > hello.rs; chmod 755 $W; chmod 644 hello.rs
cat > sleep.rs <<'X'
use std::io::Write;
fn main() { println!("up"); std::io::stdout().flush().unwrap(); std::thread::sleep(std::time::Duration::from_secs(4)); println!("woke"); }
X
cat > kids.rs <<'X'
fn main() { std::process::Command::new("sh").arg("-c").arg("(sleep 3; echo late) &").status().unwrap(); println!("main ends"); }
X
cat > eat.rs <<'X'
fn main() { let mut s = String::new(); std::io::stdin().read_line(&mut s).unwrap(); println!("{s:?}"); let c = std::process::Command::new("cat").status().unwrap(); println!("{c}"); }
X
cat > tests.rs <<'X'
#[test] fn a() { std::thread::sleep(std::time::Duration::from_secs(20)); }
#[test] fn b() { std::process::Command::new("sleep").arg("21").status().unwrap(); }
fn main() {}
X
$PON run hello.rs; $PON run hello.rs
echo "=== standby killed or stopped"; pkill -KILL -f __standby; $PON run hello.rs; echo $?; sleep 0.3; pkill -STOP -f __standby; timeout 10 $PON run hello.rs; echo $?; pkill -CONT -f __standby; timeout 10 $PON run hello.rs
echo "=== daemon stopped (SIGSTOP)"; pkill -STOP -f __daemon; timeout 10 $PON run hello.rs; echo $?; pkill -CONT -f __daemon
echo "=== daemon ended with TERM while a program runs"; $PON run sleep.rs & sleep 1; pkill -TERM -f __daemon; wait $!; echo $?; $PON run hello.rs
echo "=== socket removed, folder removed"; rm /tmp/pon-$U/*.sock; $PON run hello.rs; ls /tmp/pon-$U; rm -rf /tmp/pon-$U; $PON run hello.rs; echo $?; pgrep -fc __daemon; $PON stop; pgrep -fc __daemon; pkill -f __daemon
echo "=== compiler replaced"; $PON run hello.rs; cp $P0 pon.new; printf 'x' >> pon.new; mv pon.new pon; $PON run hello.rs; $PON run hello.rs; pgrep -fc __daemon; $PON stop; pkill -f __daemon
echo "=== children that stay, input shared"; time $PON run kids.rs; time ($PON run kids.rs | cat); printf 'one\ntwo\nthree\n' | $PON run eat.rs; printf 'one\ntwo\n' > in; $PON run eat.rs < in; (sleep 0.5; echo late) | $PON run eat.rs
echo "=== client of tests leaves"; timeout -s INT 1 $PON test tests.rs --timeout 15; sleep 1; echo "left: $(pgrep -fc 'sleep 21')"; pkill -f 'sleep 21'; $PON run hello.rs
echo "=== two users"; sudo useradd -m lxtwo; for i in 1 2 3 4; do $PON run hello.rs & sudo -u lxtwo $PON run $W/hello.rs & done; wait; ls -ld /tmp/pon-*; sudo $PON run hello.rs; ls -ld /tmp/pon-*; sudo -u lxtwo $PON stop; $PON run hello.rs; ps -eo user,args | grep '[_]_daemon'; sudo XDG_RUNTIME_DIR=/tmp/pon-$U $PON run hello.rs; ls -ln /tmp/pon-$U
echo "=== full disk"; mkdir small; sudo mount -t tmpfs -o size=64k,mode=777 none small; $PON build hello.rs -o small/x; echo $?; ls -la small; sudo umount small
echo "=== terminal"; script -qec "$PON run hello.rs" /dev/null | od -c | head -2; (sleep 1; printf 'typed\n\004') | script -qec "$PON run eat.rs" /dev/null; echo; (sleep 1.5; printf '\003') | script -qec "$PON run sleep.rs; echo code \$?" /dev/null; pgrep -af sleep.rs
$PON stop; cd $R
echo "=== sums"; EVERY=1 bash lx/cross.sh target/release/pon
echo "=== older systems"; for i in buildpack-deps:bullseye almalinux:8; do echo "--- $i"; timeout 400 docker run --rm -v $R:/src:ro -v $HOME/.rustup:/rustup:ro -v $W:/box -w /box -e RUSTUP_HOME=/rustup -e CARGO_HOME=/tmp/cargo -e CARGO_TARGET_DIR=/tmp/t $i sh -c '
command -v cc > /dev/null || dnf install -y gcc > /tmp/inst 2>&1; export PATH=$(ls -d /rustup/toolchains/1.100.1*/bin | head -1):$PATH; cargo build --release --manifest-path /src/Cargo.toml -p pon > /tmp/log 2>&1 || tail -5 /tmp/log
P=/tmp/t/release/pon; ldd --version | head -1; echo "fn main() { println!(\"{}\", std::path::Path::new(\"/etc\").is_dir()); } #[test] fn t() {}" > /tmp/s.rs; $P run /tmp/s.rs; echo "run $?"; $P test /tmp/s.rs; echo "test $?"; $P run --no-daemon hello.rs; echo "run --no-daemon $?"; $P build /tmp/s.rs -o /tmp/s; /tmp/s; echo "built $?"; rustc -Awarnings /tmp/s.rs -o /tmp/r; /tmp/r; echo "rustc $?"' 2>&1 | grep -v 'Unable to find\|Pull\|Digest\|Waiting\|Verifying\|Download'; done
