#!/bin/bash
# lycbrt.sh PON: cbrt of all f32 and of many f64, beside rustc; and the time it takes.
PON=$(realpath $1); W=$(mktemp -d); cp lx/t2/cbrt*.rs $W; cd $W
for f in cbrt cbrtspeed; do rustc -O -Awarnings --edition 2024 $f.rs -o $f.r; $PON build --no-daemon --release $f.rs -o $f.p; $PON build --no-daemon $f.rs -o $f.d; done
for m in 0 1 2 3 4; do for e in r p d; do python3 -c "
import subprocess,resource,sys
b=9e9
for _ in range(3):
    a=resource.getrusage(resource.RUSAGE_CHILDREN).ru_utime; o=subprocess.run(['./cbrtspeed.$e','$m'],capture_output=True,text=True).stdout; b=min(b,resource.getrusage(resource.RUSAGE_CHILDREN).ru_utime-a)
print('time mode $m $e %.1f ns'%(b/20e6*1e9), o.strip())"; done; done
cmpr() { ./cbrt.r "$@" > r$2$3 & ./cbrt.p "$@" > p$2$3; wait $!; cmp -s r$2$3 p$2$3 && echo "same $* ($(wc -l < r$2$3) sums)" || echo "DIFFERENT $*: $(diff r$2$3 p$2$3 | grep -c '^<') sums of $(wc -l < r$2$3)"; }
for w in any sub one cube half edge; do for s in 1 2; do cmpr 60000 $s $w x; ./cbrt.d 60000 $s $w x > dd; cmp -s dd r$s$w && echo "debug same" || { echo "debug DIFFERENT"; diff dd r$s$w | head -5; }; done; done
for w in any sub one cube half; do for s in 11 12; do cmpr 40000000 $s $w & done; wait; done
for i in 0 1 2 3 4 5 6 7; do cmpr 536870912 $((i * 536870912)) f32 & [ $((i % 2)) = 1 ] && wait; done; wait
