#!/bin/bash
# found.sh PON: the faults of this review once more, each with rustc beside it.
PON=$(realpath $1); W=$(mktemp -d /tmp/lxj.XXXX); chmod 755 $W; cp lx/found/*.rs $W; cd $W; U=$(id -u); unset XDG_RUNTIME_DIR
for f in lx01 lx02 lx03 lx04; do echo "=== $f"; rustc -Awarnings $f.rs -o r 2>/dev/null; TMPDIR= ./r; for m in "" --release; do $PON build $m $f.rs -o p > /dev/null; TMPDIR= ./p; done; TMPDIR= $PON run $f.rs; done
cat > t.rs <<'X'
#[test] fn prints_much() { for i in 0..30000 { println!("line {i}"); } }
#[test] fn quick() {}
fn main() {}
X
echo "=== tests, allowed"; time $PON test t.rs --timeout 5
echo "=== tests, without pidfd_open"; $PON stop; time sudo systemd-run -q --pipe --wait --uid=$U -p WorkingDirectory=$W -p SystemCallErrorNumber=ENOSYS -p "SystemCallFilter=~pidfd_open" timeout 60 bash -c "$PON test t.rs --timeout 5 2>&1 | cut -c1-150 | grep -v 'line [0-9]'; $PON test --no-daemon t.rs --timeout 5 2>&1 | cut -c1-150 | grep -v 'line [0-9]'; $PON stop"
