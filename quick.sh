#!/bin/sh
# Fast deterministic samples of the full tests. Fail if the Rust oracle is absent.
set -eu
cd "$(dirname "$0")"
rustc --version
cargo test -p tovi_front -p tovi_ir --lib -- --exact check::operator_tables import_tables
cargo test -p tovi_codegen -p tovi_emit --test cases -- --exact reused_emitter
cargo test -p tovi_front --test diagnostics
cargo test -p tovi_front --test verdicts -- --exact verdicts
cargo test -p tovi_front --test programs -- --exact literal_results
cargo test -p tovi_front --test features -- --include-ignored --exact regressions quick_math
cargo test -p tovi_codegen -p tovi_opt -p tovi_emit --test cases -- --ignored quick_
