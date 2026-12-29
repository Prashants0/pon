#!/bin/bash
# lzrob.sh: one test of the suite that ended early, alone and with its reason, then all of them one at a time.
cargo test -p pon_front --test robustness --no-run 2>&1 | tail -1
for i in 1 2 3; do cargo test -p pon_front --test robustness long_chains -- --nocapture 2>&1 | grep -a 'overflow\|^test \|panicked\|slow' -A2 | cut -c1-300; echo "exit ${PIPESTATUS[0]}"; done
for i in 1 2; do cargo test -p pon_front --test robustness 2>&1 | grep -a 'overflow\|^test ' ; done
echo "one at a time"; cargo test -p pon_front --test robustness -- --test-threads 1 --skip deep_nesting 2>&1 | grep -a 'overflow\|^test \|panicked\|slow' | cut -c1-300
