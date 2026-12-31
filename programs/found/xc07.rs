// Fault (Low): the error of File::set_len for more than i64::MAX has the text of an older Rust.
// Place: crates/tovi_front/src/sys_darwin.tovi, `OffsetError` (TryFromIntError itself is right: u8::try_from(300))
// How to see it: tovi build xc07.rs -o p && ./p
// expected (rustc 1.100.1): Custom { kind: InvalidInput, error: TryFromIntError(PosOverflow) } number too large to fit in target type
// got: Custom { kind: InvalidInput, error: TryFromIntError(()) } out of range integral type conversion attempted
fn main() {
    let f = std::fs::OpenOptions::new().write(true).open("/dev/null").unwrap();
    let e = f.set_len(u64::MAX).unwrap_err();
    println!("{e:?} {e}");
}
