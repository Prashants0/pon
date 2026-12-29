#!/bin/bash
# all.sh random FROM TO SECONDS | writes: panics at each step against rustc, with a memory guard.
export SS=$PWD/out; mkdir -p out/uf/fz out/uf/w; cp target/release/pon out/uf/pon0; cc -O1 -dynamiclib -o out/uf/guard.dylib crates/pon_fuzz/src/guard.c
w=$1; shift
if [ $w = random ]; then J=4 LIM=$3 python3 uf/fuzz.py $1 $2 | grep -vE "^ *(\||-->|[0-9]+ \||note)|^$" | cut -c1-600; else python3 uf/wr.py 1/1 out/uf/pon0 1200; fi
