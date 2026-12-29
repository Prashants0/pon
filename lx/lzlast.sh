#!/bin/bash
# lzlast.sh PON: the faults of this review, rustc beside Pon; then strict memory accounting.
PON=$(realpath $1); W=$(mktemp -d /tmp/lzl.XXXX); chmod 755 $W; cp lx/found/lz*.rs $W; cd $W; unset XDG_RUNTIME_DIR
for f in lz03 lz05 lz01 lz02 lz04; do rustc -O -Awarnings --edition 2024 $f.rs -o $f.r; $PON build --no-daemon $f.rs -o $f.d > /dev/null; $PON build --no-daemon --release $f.rs -o $f.p > /dev/null; for e in r d p; do echo "--- $f $e"; ./$f.$e 2>&1; done; done
echo "=== strict accounting"; free -m | head -2; sudo sysctl vm.overcommit_memory=2 vm.overcommit_ratio=80; for e in r p; do echo "--- $e"; ./lz01.$e 7000 2>&1; done; sudo sysctl vm.overcommit_memory=0
