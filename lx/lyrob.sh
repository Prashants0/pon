#!/bin/bash
# lyrob.sh: the suite that ended early, a few times.
cargo test -p pon_front --test robustness --no-run 2>&1 | tail -1; for i in 1 2 3 4; do cargo test -p pon_front --test robustness 2>&1 | grep -a 'overflow\|^test ' ; echo "exit ${PIPESTATUS[0]}"; done
echo "one at a time"; cargo test -p pon_front --test robustness -- --test-threads 1 2>&1 | grep -a 'overflow\|^test '; echo "release"; cargo test --release -p pon_front --test robustness 2>&1 | grep -a 'overflow\|^test '
