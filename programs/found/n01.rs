// Silent wrong result (Piece 2, b900b84 / af4d2e8): eprintln!/eprint! ignore write errors on a broken pipe and exit 0.
// b900b84 sets signal(SIGPIPE, SIG_IGN) in Runtime::Start (crates/tovi_codegen/src/runtime.rs:64-66) and checks stdout errors,
// but write_error() (crates/tovi_front/src/lower/text.rs:216-219) discards the return value of CFn::Write to fd 2.
// How to see it:
//   rustc --edition=2024 n01.rs -o /tmp/n01_r && (set -o pipefail; /tmp/n01_r 2>&1 >/dev/null | head -n 1 >/dev/null; echo "rustc:${PIPESTATUS[0]}")
//   tovi25 build n01.rs -o /tmp/n01_pd && (set -o pipefail; /tmp/n01_pd 2>&1 >/dev/null | head -n 1 >/dev/null; echo "tovi_d:${PIPESTATUS[0]}")
//   tovi25 build --release n01.rs -o /tmp/n01_po && (set -o pipefail; /tmp/n01_po 2>&1 >/dev/null | head -n 1 >/dev/null; echo "tovi_o:${PIPESTATUS[0]}")
// Expected (rustc debug and -O): exits 101 (panicked: failed printing to stderr: Broken pipe).
// Actual (tovi25 debug and --release): exits 0.
fn main() {
    for i in 0..10000 {
        eprintln!("err line {i} xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx");
    }
}
