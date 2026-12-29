W=$(mktemp -d); N=target/release/pon
for f in lx/y/*.rs; do echo "== $f"; rustc -Awarnings --edition 2024 $f -o $W/r 2> $W/e && $W/r || grep -m1 '^error' $W/e; for m in "" --release; do $N build --no-daemon $m $f -o $W/p 2>&1 | grep -m1 '^error' || { timeout 10 $W/p; echo "exit $?"; }; done; done
cargo test --release -p pon_front --test robustness long_chains 2>&1 | tail -12
