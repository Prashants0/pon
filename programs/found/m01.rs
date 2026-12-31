// Raw release heap leaks 16-byte free lists on malloc(0). No source-level path confirmed.
// Append this test to crates/tovi_codegen/tests/heap.rs in a scratch copy.
// cargo test -p tovi_codegen --test heap zero_churn -- --nocapture
// Observed 8,290,304 bytes for 1,024 pairs. malloc(1) takes only one unit.
// Normalize 0 before looking up the size class, so refill never replaces a nonempty list.
#[test]
fn zero_churn() {
    let heap = Heap::new(1, false);
    for _ in 0..1024 {
        let p = heap.malloc(0);
        assert_ne!(p, 0);
        heap.free(p);
    }
    assert_eq!(heap.units(), 8192);
}
