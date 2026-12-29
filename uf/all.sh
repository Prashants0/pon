#!/bin/bash
# all.sh random FROM TO SECONDS | groups GROUP..: panics at each step against rustc, with a memory guard.
export SS=$PWD/out; mkdir -p out/uf/fz out/uf/w; cp target/release/pon out/uf/pon0; cc -O1 -dynamiclib -o out/uf/guard.dylib crates/pon_fuzz/src/guard.c
w=$1; shift
if [ $w = random ]; then J=4 LIM=$3 python3 uf/fuzz.py $1 $2 | cut -c1-900; else W=out/uf/w K=34 python3 -u uf/mine.py out/uf/pon0 "$@" | cut -c1-700; fi
