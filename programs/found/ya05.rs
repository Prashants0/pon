// tovi-layout e4fd65e28. `Some` of a very long list of `()` is `None`, debug and --release, Linux x64 seen.
// Expected (rustc): "Some(18446744073709551551) Some(18446744073709551551)". Got (Tovi): "None None".
// Cause: crates/tovi_front/src/layout.rs, HIGHEST, ADDRESSES and `piece`: the numbers from u64::MAX-127 to u64::MAX-64 (for a Vec all from
// 2^63 to u64::MAX-64) are taken for lengths that never occur. Elements without size can be there in any number up to
// usize::MAX, so for them no length is free. Slices and vectors of such elements (also Box<[()]>, Rc<[()]>) must have no
// niche in the length (a slice has one in its address, as in rustc).
fn main() {
    let n = usize::MAX - 64;
    let v = vec![(); usize::MAX];
    let s: Option<&[()]> = Some(&v[..n]);
    let o: Option<Vec<()>> = Some(vec![(); n]);
    println!("{:?} {:?}", s.map(|s| s.len()), o.map(|o| o.len()));
}
