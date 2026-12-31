// Release allocator leaks 8 KB/call and orphans the entire 16-byte free list on malloc(0),
// reachable from valid Tovi via Vec<Z>::extend_from_slice on a zero-sized type with manual Clone.
// Cause: heap.rs::malloc computes (0 - 1) >> 4 >= 128 and calls Refill(0), which overwrites
// STATE[1] with a fresh unit; list.rs:544 also omits `if e.size > 0` before `self.ensure`.
// Repro: `tovi build --release --no-daemon m02.rs -o m02 && /usr/bin/time -l ./m02` (~80 MB RSS)
// vs `TOVI_SYSTEM_MALLOC=1 /usr/bin/time -l ./m02` (~1.6 MB) and `rustc --edition 2024 -O m02.rs` (~1.7 MB).
// Repair: normalize 0 in heap.rs::malloc (`subs_imm(true, A, 0, 1); csel(true, A, ZR, A, LO)`)
// and guard `if e.size > 0` before `self.ensure` in crates/tovi_front/src/lower/list.rs:544.

struct Z;
impl Clone for Z {
    fn clone(&self) -> Self { Z }
}

fn main() {
    // Also populate and free 16-byte blocks to show they get permanently orphaned on the first malloc(0).
    let mut smalls: Vec<Box<u64>> = Vec::new();
    for i in 0..5000u64 {
        smalls.push(Box::new(i));
    }
    smalls.clear();

    let mut total = 0usize;
    let src = [Z];
    for _ in 0..10_000 {
        let mut v: Vec<Z> = Vec::new();
        v.extend_from_slice(&src);
        total += v.len();
    }
    println!("{total}");
}
