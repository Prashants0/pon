// c: `tovi check` takes twice as long with every adapter that has a closure: 12 filters 2.8 s, 16 more than a minute expected; map: 16 take 2.7 s (skip is fine).
// rustc 1.100.1: prints `6`
// Tovi: does not end within the limit
// Place: flow/generic.rs or traits.rs `project`: Item and the bounds of the inner iterator are asked for anew at every level, twice each.
fn main() {
    let v = vec![1u32, 2, 3];
    let s: u32 = v.iter().copied()
        .filter(|x| *x > 0).filter(|x| *x > 0).filter(|x| *x > 0).filter(|x| *x > 0).filter(|x| *x > 0).filter(|x| *x > 0).filter(|x| *x > 0).filter(|x| *x > 0)
        .filter(|x| *x > 0).filter(|x| *x > 0).filter(|x| *x > 0).filter(|x| *x > 0).filter(|x| *x > 0).filter(|x| *x > 0).filter(|x| *x > 0).filter(|x| *x > 0).sum();
    println!("{s}");
}
