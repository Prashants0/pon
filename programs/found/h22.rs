// a: take(0).next_back() runs through the iterator.
// rustc 1.100.1: prints `None 0`
// Tovi: prints `None 5`
// Place: std.tovi `Take::next_back` looks at n == 0 after its loop.
fn main() { let mut n = 0; let r = (0..5).map(|x| { n += 1; x }).take(0).next_back(); println!("{r:?} {n}"); }
