#!/bin/bash
# zi01.sh PON. pon-stable-read 93d99512b, macOS. ea3ae9f42 is right.
# A normal file behind /dev/stdin or /dev/fd/N (`<`, and here-documents of bash 3.2 and zsh) is read as empty.
# Expected: "Hello" three times, and an error (exit 1) for the wrong program.
# Got: error[missing-main] three times, and "ok: 0 functions checked" with exit 0 for the wrong program.
# Cause: crates/pon/src/files.rs `read_once` compares fstat of the handle with stat of the name. For /dev/fd/N macOS gives the same
# inode, size and times but the device of /dev/fd, so nothing is ever "the same". `retry` then opens the name again; on macOS that
# shares the position of the old handle, which is at the end: 0 bytes. (Linux: the text is right, but it always goes without the
# background process, as that looks at its own /dev/fd.)
P=${1:?}; D=$(mktemp -d); cd "$D"
echo 'fn main() { println!("Hello"); }' > good.rs; echo 'fn main() { let x: i32 = "no"; }' > bad.rs
"$P" run /dev/stdin < good.rs
"$P" run --no-daemon /dev/fd/3 3< good.rs
"$P" run /dev/stdin <<'X'
fn main() { println!("Hello"); }
X
"$P" check /dev/stdin < bad.rs; echo "exit $?"
