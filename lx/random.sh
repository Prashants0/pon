#!/bin/bash
# random.sh SEED: random programs in both modes against rustc, and random edits against a compiler without memory.
cargo build --release -p pon_fuzz 2> /dev/null; F=target/release/pon_fuzz; P=target/release/pon
timeout 400 $F fuzz --pon $P --seed ${1}000 --cases 500 --jobs 4; echo "exit $?"
timeout 500 $F fuzz --release --pon $P --seed ${1}500 --cases 700 --jobs 4; echo "exit $?"
for i in 1 2 3; do timeout 200 $F incremental --pon $P --seed $1$i; echo "exit $?"; done
