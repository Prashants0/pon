// Silent wrong output (Piece 2, b900b84): io::Error Debug prints kind: Uncategorized for every OS error except EPIPE (32).
// crates/tovi_front/src/io.tovi:15 hardcodes `if self.code == 32 { "BrokenPipe" } else { "Uncategorized" }`.
// How to see it (run with a directory on stdin, e.g. < /tmp):
//   rustc --edition=2024 n02.rs -o /tmp/n02_r && /tmp/n02_r < /tmp
//   tovi25 build n02.rs -o /tmp/n02_p && /tmp/n02_p < /tmp
// Expected (rustc debug and -O): Os { code: 21, kind: IsADirectory, message: "Is a directory" }
// Actual (tovi25 debug and --release): Os { code: 21, kind: Uncategorized, message: "Is a directory" }
use std::io::Read;
fn main() {
    let mut s = String::new();
    match std::io::stdin().read_to_string(&mut s) {
        Ok(_) => println!("unexpected ok"),
        Err(e) => println!("{e:?}"),
    }
}
