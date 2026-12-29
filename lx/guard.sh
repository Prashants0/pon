#!/bin/bash
# guard.sh PON: what is built, who may talk to the background process, and strange surroundings.
PON=$(realpath $1); W=$(mktemp -d /tmp/lxg.XXXX); chmod 755 $W; cd $W; U=$(id -u); unset XDG_RUNTIME_DIR
say() { echo; echo "=== $*"; }
t() { timeout -k 2 40 "$@"; local c=$?; echo "  -> $c"; return $c; }
cat > hello.rs <<'X'
fn main() { println!("hello {}", std::env::args().count()); }
X
cat > stat.rs <<'X'
fn main() { println!("{:?}", std::fs::metadata("/etc/passwd").map(|m| m.is_file())); }
X
cat > hyp.rs <<'X'
fn main() { let x: f64 = std::env::args().count() as f64; println!("{} {}", x.hypot(2.0), x.exp()); }
X
cat > proc.rs <<'X'
fn main() { println!("{:?} {:?}", std::process::Command::new("true").current_dir("/").status(), std::env::current_exe().map(|_| ())); let f = std::fs::File::open("/etc/passwd").unwrap(); println!("{}", format!("{f:?}").len() > 5); }
X
cat > maps.rs <<'X'
fn main() { let v = vec![1u8; 100]; let s = std::fs::read_to_string("/proc/self/maps").unwrap(); for l in s.lines() { println!("{l}"); } println!("{}", v.len()); }
X
cat > sleep.rs <<'X'
use std::io::Write;
fn main() { println!("up {}", std::process::id()); std::io::stdout().flush().unwrap(); std::thread::sleep(std::time::Duration::from_secs(8)); println!("woke"); }
X
cat > deep.rs <<'X'
fn f(n: u64) -> u64 { if n == 0 { 0 } else { 1 + f(n - 1) % 1000 } }
fn main() { println!("{}", f(1 << 40)); }
X
cat > tests.rs <<'X'
#[test] fn good() { assert_eq!(1 + 1, 2); }
#[test] fn bad() { assert_eq!(1 + 1, 3, "sum"); }
#[test] fn slow() { std::thread::sleep(std::time::Duration::from_secs(30)); }
#[test] fn crash() { std::process::abort(); }
#[test] fn loud() { for i in 0..50000 { println!("line {i}"); } panic!("x"); }
fn main() {}
X
for p in hello stat hyp proc maps sleep deep; do $PON build --no-daemon $p.rs -o $p; $PON build --no-daemon --release $p.rs -o $p.rel; rustc -Awarnings $p.rs -o $p.rustc; done
say headers; for f in hello hello.rel; do readelf -W -h -l -d -V -r $f 2>&1; done; readelf -W -l -d hello.rustc | grep -E 'RELRO|STACK|BIND|FLAGS|LOAD'; file hello hello.rel; ls -l hello hello.rustc; readelf -WS hello | head; objdump -p hello | tail -20; (command -v eu-elflint && eu-elflint --gnu-ld hello); nm -D hello | head; gdb --version 2>/dev/null | head -1
say "file rights under umask"; for m in 000 022 077 777; do (umask $m; rm -f um um2; $PON build --no-daemon hello.rs -o um; rustc hello.rs -o um2; stat -c '%a %n' um um2; ls -a | grep tmp); done
say "over existing file, link, folder, other rights"; echo old > ex; chmod 600 ex; $PON build --no-daemon hello.rs -o ex; stat -c %a ex; ln -s target lnk; $PON build --no-daemon hello.rs -o lnk; ls -l lnk target 2>&1; mkdir fold; $PON build --no-daemon hello.rs -o fold; echo $?; ./sleep > /dev/null & sleep 0.3; $PON build --no-daemon sleep.rs -o sleep; echo "running file replaced: $?"; $PON build --no-daemon hello.rs -o /nodir/x; echo $?; $PON build --no-daemon hello.rs -o /proc/x; echo $?
say "writable and executable at once?"; for f in ./maps ./maps.rel; do $f > m; grep -c rwx m; cat m; done; $PON run maps.rs > m; grep -c 'rwx' m; cat m
for d in $(pgrep -f __daemon); do echo "daemon $d"; tr '\0' ' ' < /proc/$d/cmdline; echo; grep -c rwx /proc/$d/maps; grep rwx /proc/$d/maps; ls -l /proc/$d/fd; tr '\0' '\n' < /proc/$d/environ; ls -ld /tmp/pon-$U; ls -la /tmp/pon-$U; grep -E 'Sig' /proc/$d/status; done
say "another user"; sudo useradd -m lxother; SOCK=$(ls /tmp/pon-$U/*.sock); cat > talk.py <<'X'
import socket, sys
s = socket.socket(socket.AF_UNIX); s.settimeout(3)
try: s.connect(sys.argv[1]); s.send(b'\xff\xff\xff\xffstop' if len(sys.argv) < 3 else bytes.fromhex(sys.argv[2])); print('connected, answer', s.recv(10))
except Exception as e: print(type(e).__name__, e)
X
sudo -u lxother ls -la /tmp/pon-$U; sudo -u lxother python3 $W/talk.py $SOCK; chmod 755 /tmp/pon-$U; chmod 777 $SOCK; echo "opened by hand:"; sudo -u lxother python3 $W/talk.py $SOCK; sudo python3 $W/talk.py $SOCK; echo "client with a folder open to all:"; t $PON run hello.rs; chmod 700 /tmp/pon-$U; t $PON run hello.rs
say "other user has prepared our folder"; $PON stop; rm -rf /tmp/pon-$U; sudo -u lxother mkdir -m 777 /tmp/pon-$U; t $PON run hello.rs; t $PON check hello.rs; t $PON test tests.rs --timeout 1 | tail -5; $PON stop; echo "stop $?"; ls -la /tmp/pon-$U; sudo rm -rf /tmp/pon-$U
sudo -u lxother mkdir -m 777 /tmp/trap; sudo -u lxother ln -s /tmp/trap /tmp/pon-$U; t $PON run hello.rs; ls -la /tmp/trap; sudo rm -rf /tmp/trap /tmp/pon-$U
say "other user has prepared the names of the pool"; P=$(sh -c 'echo $$'); sudo -u lxother python3 -c "
import os
for i in range($P, $P + 3000):
    try: os.symlink('/tmp/lxvictim', f'/tmp/pon-shm-{i}.bin')
    except OSError: pass"; for i in 1 2 3; do t $PON run hello.rs; done; ls -l /tmp/lxvictim 2>&1; pgrep -f __daemon | while read d; do ls -l /proc/$d/fd | grep -c shm; done; $PON stop; sudo find /tmp -maxdepth 1 -name 'pon-shm-*' -delete; $PON run hello.rs; $PON run hello.rs; ls /tmp | grep pon; pgrep -f __daemon | while read d; do ls -l /proc/$d/fd | grep -i shm; done
say "tests"; t $PON test tests.rs --timeout 2 | cut -c1-200 | head -40; t $PON test --no-daemon tests.rs --timeout 2 | cut -c1-200 | tail -5
say "signals through run"; (timeout -s INT 1 $PON run sleep.rs; echo "INT $?"); (timeout -s TERM 1 $PON run sleep.rs; echo "TERM $?"); (timeout -s KILL 1 $PON run sleep.rs; echo "KILL $?"); (timeout -s HUP 1 $PON run sleep.rs; echo "HUP $?"); sleep 1; echo "left over: $(pgrep -fc 'standby|__runner|sleep.rs')"; ps -ef | grep -i pon | grep -v grep | head
nohup $PON run hello.rs 2>&1 | cat; (trap '' INT HUP; $PON run --no-daemon /dev/stdin <<< 'fn main() { println!("{}", std::fs::read_to_string("/proc/self/status").unwrap().lines().filter(|l| l.starts_with("SigIgn")).count()); }')
cat > ign.rs <<'X'
fn main() { print!("{}", std::fs::read_to_string("/proc/self/status").unwrap().lines().filter(|l| l.starts_with("Sig") || l.starts_with("Shd")).map(|l| format!("{l}\n")).collect::<String>()); }
X
$PON build ign.rs -o ign; rustc ign.rs -o ign.r; echo rustc; (trap '' HUP INT; ./ign.r); echo built; (trap '' HUP INT; ./ign); echo run; (trap '' HUP INT; $PON run ign.rs); echo run --no-daemon; (trap '' HUP INT; $PON run --no-daemon ign.rs)
say "daemon killed while programs run"; for i in 1 2 3 4 5; do $PON run sleep.rs > k$i 2>&1 & p[$i]=$!; done; sleep 1; pkill -KILL -f __daemon; for i in 1 2 3 4 5; do wait ${p[$i]}; echo "client $? $(cat k$i | tr '\n' '|')"; done; t $PON run hello.rs; sleep 9; ps -ef | grep -i pon | grep -v grep | head -5
say "many clients and edits"; mkdir many; for i in $(seq 1 60); do echo "fn main() { println!(\"n {}\", $i * 2); }" > many/$i.rs; done; bad=0
for r in 1 2 3; do for i in $(seq 1 60); do (o=$($PON run many/$i.rs 2>&1); [ "$o" = "n $((i * 2 * r))" ] || echo "wrong in round $r: $i $o") & done; wait; for i in $(seq 1 60); do echo "fn main() { println!(\"n {}\", $i * 2 * $((r + 1))); }" > many/$i.rs; done; done; echo done
for i in $(seq 1 60); do (for k in 1 2 3 4 5 6; do $PON run many/1.rs; done) & done | sort | uniq -c; wait
pgrep -f __daemon | while read d; do ls /proc/$d/fd | wc -l; grep VmRSS /proc/$d/status; done
say "stack"; t $PON run deep.rs; t ./deep; t ./deep.rustc; (ulimit -s 512; t $PON run hello.rs; t $PON run --no-daemon hello.rs; t ./hello); (ulimit -s unlimited; t $PON run hello.rs; t ./hello); (ulimit -v 200000; t ./hello; t $PON run hello.rs); (ulimit -n 20; t $PON run hello.rs)
say "odd socket folders"; mkdir -m 700 sd; ln -s sd sl; PON_SOCKET_DIR=$W/sl t $PON run hello.rs; PON_SOCKET_DIR=$W/nothere t $PON run hello.rs; PON_SOCKET_DIR=rel t $PON run hello.rs; PON_SOCKET_DIR= t $PON run hello.rs; L=$W/$(printf 'l%.0s' $(seq 1 150)); mkdir -m 700 $L; PON_SOCKET_DIR=$L t $PON run hello.rs; ls $L; PON_SOCKET_DIR=$L $PON stop
say "time"; $PON run hello.rs; $PON run hello.rs; time (for i in $(seq 100); do $PON run hello.rs; done > /dev/null); time (for i in $(seq 100); do $PON run --no-daemon hello.rs; done > /dev/null); time (for i in $(seq 100); do ./hello; done > /dev/null); time (for i in $(seq 100); do ./hello.rustc; done > /dev/null)
$PON stop
say "no /proc"; sudo unshare -m bash -c "mount --make-rprivate /; mount -t tmpfs none /proc; for p in hello stat hyp proc; do echo \$p; setpriv --reuid=$U --clear-groups $W/\$p; setpriv --reuid=$U --clear-groups $W/\$p.rustc; done; cd $W; for f in '' --no-daemon; do timeout 20 setpriv --reuid=$U --clear-groups $PON run \$f hello.rs; echo \$?; done; timeout 20 setpriv --reuid=$U --clear-groups $PON run proc.rs; timeout 20 setpriv --reuid=$U --clear-groups $PON build hello.rs -o np; echo \$?"; pkill -f __daemon; rm -rf /tmp/pon-$U
for c in pidfd_open close_range memfd_create signalfd4 epoll_pwait2 mprotect; do say "without $c"; sudo systemd-run -q --pipe --wait --uid=$U -p WorkingDirectory=$W -p SystemCallErrorNumber=EPERM -p "SystemCallFilter=~$c" timeout 40 bash -c "for i in 1 2 3; do $PON run hello.rs; echo \$?; done; $PON run sleep.rs & sleep 0.5; time $PON run hello.rs; wait; $PON test tests.rs --timeout 1 | tail -3; $PON run --no-daemon hello.rs; ./hello; $PON stop"; done
say "/tmp without exec, and read only"; sudo unshare -m bash -c "mount --make-rprivate /; cp -r $W /home/lxw; chown -R $U /home/lxw; cd /home/lxw; mount -t tmpfs -o noexec,mode=1777 none /tmp; for i in 1 2; do setpriv --reuid=$U --clear-groups $PON run hello.rs; done; setpriv --reuid=$U --clear-groups $PON stop; mount -o remount,ro /tmp; setpriv --reuid=$U --clear-groups $PON run hello.rs; echo \$?; setpriv --reuid=$U --clear-groups $PON build hello.rs -o h9; echo \$?"
say containers; mkdir box; cp $PON box/pon; cp hello stat hyp proc hello.rel hello.rs maps box/; for p in hello stat hyp proc; do cp $p.rustc box/; done
for i in alpine:3.22 ubuntu:20.04 debian:11 debian:12 ubuntu:22.04 debian:13 almalinux:8 almalinux:9; do echo "--- $i"; timeout 120 docker run --rm -v $W/box:/box -w /box $i sh -c 'for p in hello hello.rel stat hyp proc; do echo "$p:"; ./$p 2>&1; echo " $?"; [ -e $p.rustc ] && { ./$p.rustc 2>&1; echo " rustc $?"; }; done; ./pon --version; ./pon run hello.rs; echo $?; ./pon run hello.rs; ./pon build hello.rs -o /tmp/h; echo $?; /tmp/h; echo $?' 2>&1 | grep -v -i 'pull\|digest\|waiting\|verifying\|download\|status:'; done
