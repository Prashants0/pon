#!/bin/bash
# lzmath.sh PON: exp, exp2, ln, log2 and powf of the older version of the C library beside rustc; bits and time.  Error of the quick cbrt.
PON=$(realpath $1); W=$(mktemp -d /tmp/lzm.XXXX); cp lx/t3/math.rs lx/t3/cbrterr.c $W; cd $W; unset XDG_RUNTIME_DIR
gcc -O2 -ffp-contract=off -fno-builtin cbrterr.c -o ce -lm; for i in 1 2 3 4; do ./ce $i 60000000 & done; wait
rustc -O -Awarnings --edition 2024 math.rs -o r; rustc -Awarnings --edition 2024 math.rs -o rd; $PON build --no-daemon math.rs -o d; $PON build --no-daemon --release math.rs -o p; ldd --version | head -1; readelf -V p | grep -o 'Name: GLIBC[^ ]*' | sort | uniq -c; readelf -V r | grep -o 'Name: GLIBC[^ ]*' | sort | uniq -c
./r edge 0 > e.r; for x in "./rd" "./d" "./p" "$PON run math.rs --" "$PON run --release math.rs --"; do $x edge 0 > e.x; cmp -s e.r e.x && echo "edge same ($(wc -l < e.r) lines): $x" || { echo "edge DIFFERENT: $x: $(diff e.r e.x | grep -c '^<')"; diff e.r e.x | head -8; }; done
for m in f64 f32; do for s in 0 2 4 6; do for e in r p; do for q in $s $((s + 1)); do ./$e $m $q > $m.$q.$e & done; done; wait; for q in $s $((s + 1)); do cmp -s $m.$q.r $m.$q.p && echo "$m $q same ($(wc -l < $m.$q.r))" || { echo "$m $q DIFFERENT"; diff $m.$q.r $m.$q.p | head -4; }; done; done; done
./d f64 1 > x; cmp x f64.1.r && echo "debug same"; $PON run --release math.rs -- f64 1 > x; cmp x f64.1.r && echo "run same"
for k in 0 1 2 3 4 5 6; do echo "time $k: $(for e in "./r" "./p" "$PON run --release math.rs --"; do echo -n "${e:0:3} "; for i in 1 2 3; do $e speed $k 2>&1 >/dev/null; done | sort -n | head -1 | tr '\n' ' '; done)"; done; $PON stop
