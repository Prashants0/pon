#!/bin/bash
# lypid.sh PON: pidfd_open (and more) refused: children that end together, tests, signals, nobody left behind.
PON=$(realpath $1); W=$(mktemp -d /tmp/lyp.XXXX); chmod 755 $W; cp lx/t2/*.rs $W; cd $W; U=$(id -u); unset XDG_RUNTIME_DIR
echo 'fn main() { println!("n {}", std::env::args().nth(1).unwrap()); }' > one.rs
printf 'use std::io::Write;\nfn main() { println!("up {}", std::process::id()); std::io::stdout().flush().unwrap(); std::thread::sleep(std::time::Duration::from_secs(6)); println!("woke"); }\n' > sleep.rs
rustc -Awarnings --edition 2024 mask.rs -o mask.r; $PON build --no-daemon mask.rs -o mask.p
cat > in.sh <<'Y'
export PON_SOCKET_DIR=$1; mkdir -m 700 $1; now() { date +%s%N; }; ms() { echo "$1 $(( ($(now) - $2) / 1000000 )) ms"; }
dog() { pgrep -u $(id -u) -f "__daemon $PON_SOCKET_DIR" | head -1; }
$PON run one.rs -- a; a=$(now); for r in 1 2 3 4; do for i in $(seq 1 80); do (o=$(timeout 30 $PON run one.rs -- $i 2>&1); c=$?; [ "$o" = "n $i" ] || echo "WRONG $i: $c $o") & done; wait; done; ms "320 programs, 80 at once:" $a
D=$(dog); echo "daemon $D, zombies: $(ps -o stat= --ppid $D | grep -c Z), children $(ps -o pid= --ppid $D | wc -l)"
a=$(now); for i in $(seq 1 100); do $PON run one.rs -- $i; done > /dev/null; ms "100 in a row:" $a
for p in "$PON run mask.rs" "$PON run --no-daemon mask.rs" ./mask.p ./mask.r; do echo "$p"; timeout 40 $p; echo " -> $?"; done
for f in "" --no-daemon; do a=$(now); timeout 60 $PON test $f many.rs --timeout 10 > o 2>&1; echo "test $f -> $? $(tail -1 o | cut -c1-150)"; ms " took" $a; grep -c '^FAILED\|FAILED' o; done
timeout -s INT 1 $PON run sleep.rs; echo "INT $?"; timeout -s KILL 1 $PON run sleep.rs; echo "KILL $?"; sleep 0.5; echo "left: $(ps -o pid=,stat=,args= --ppid $D | grep -vc '__standby')"
$PON run sleep.rs > /dev/null & sleep 0.5; t0=$(awk '{print $14+$15}' /proc/$D/stat); sleep 3; t1=$(awk '{print $14+$15}' /proc/$D/stat); echo "daemon used $((t1 - t0)) ticks in 3 s"; a=$(now); $PON check one.rs; ms "check meanwhile" $a; wait
a=$(now); timeout 20 $PON test sl.rs --timeout 1 | tail -1; ms "test that is too slow" $a
(trap '' CHLD; timeout 20 $PON test --no-daemon few.rs | tail -2; timeout 20 $PON run --no-daemon one.rs -- ign; echo "ignored CHLD $?")
echo "zombies at the end: $(ps -o stat= --ppid $D | grep -c Z)"; $PON stop; sleep 0.3; [ -d /proc/$D ] && echo "daemon still there"; true
Y
echo '#[test] fn slow() { std::thread::sleep(std::time::Duration::from_secs(30)); } fn main() {}' > sl.rs; echo '#[test] fn a() {} #[test] fn b() { println!("{}", "y".repeat(100000)); } fn main() {}' > few.rs
echo "=== everything allowed"; PON=$PON bash in.sh $W/s0
n=0; for x in "pidfd_open EPERM" "pidfd_open ENOSYS" "pidfd_open:signalfd4 EPERM" "memfd_create EPERM" "memfd_create ENOSYS" "pidfd_open:memfd_create:signalfd4:close_range ENOSYS"; do set -- $x; n=$((n + 1)); echo; echo "=== refused: $x"
timeout 250 sudo systemd-run -q --pipe --wait --uid=$U -p WorkingDirectory=$W -p SystemCallErrorNumber=$2 -p "SystemCallFilter=~${1//:/ }" -p Environment="PON=$PON PATH=$PATH HOME=$HOME" bash in.sh $W/s$n; echo "end $?"; done
