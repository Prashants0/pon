#!/bin/sh
# Fast deterministic samples of the full tests. Fail if the Rust oracle is absent.
set -eu
cd "$(dirname "$0")"
rustc --version
cargo test -p pon_front -p pon_ir --lib -- --exact check::operator_tables import_tables
cargo test -p pon_codegen -p pon_emit --test cases -- --exact reused_emitter
cargo test -p pon_front --test diagnostics
cargo test -p pon_front --test verdicts -- --exact verdicts
cargo test -p pon_front --test programs -- --exact literal_results
cargo test -p pon_front --test features -- --include-ignored --exact regressions quick_math
cargo test -p pon_codegen -p pon_opt -p pon_emit --test cases -- --ignored quick_
