// a: {:?} of a TryFromIntError.
// rustc 1.100.1: prints `Err(TryFromIntError(PosOverflow)) Err(TryFromIntError(NegOverflow))`
// Pon: prints `Err(TryFromIntError(())) Err(TryFromIntError(()))`
// Place: std.pon `TryFromIntError(())`; rustc 1.100 keeps the reason.
fn main() { println!("{:?} {:?}", u8::try_from(300), u8::try_from(-1)); }
