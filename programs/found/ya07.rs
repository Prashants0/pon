// tovi-layout e4fd65e28. `Some(&())` is `None` for one element of a very long list of `()`. Debug only, Linux ARM64 seen;
// 80f274413 is right in both modes, and --release of this version is right too.
// Expected (rustc): "end". Got (Tovi, debug): "nth 64", "back 64", "end".
// Cause: crates/tovi_front/src/std.tovi:2098-2110 (Iter::next, next_back) with `special::STEP` in lower/known.rs:479 (`size.max(1)`):
// elements without size get the address base + index, so the index u64::MAX-64 makes an "address" that layout.rs uses as the
// number of `None`. More variants or nested Options take more such numbers. Either all elements without size have the same address
// (count apart from it, as rustc does), or `&T` with a T without size offers no niche.
#[inline(never)]
fn nth(v: &[()], n: usize) -> Option<&()> { v.iter().nth(n) }
fn main() {
    let v = vec![(); usize::MAX];
    for k in 2..300 {
        let n = usize::MAX - k;
        if nth(&v, n).is_none() { println!("nth {k}"); }
        if v[..=n].iter().next_back().is_none() { println!("back {k}"); }
    }
    println!("end");
}
