// CRITICAL (wrong accept, use-after-free in debug & --release): `Vec::splice` returns `Splice<'_, I>` whose `Drop` pushes into the borrowed `Vec` (`std.tovi:3172`) after `v` is freed; rustc rejects E0597 (`v` does not live long enough), tovi accepts when `I` is not itself in `LATE` (e.g. `Range` or `Empty`). crates/tovi_front/src/flow/generic.rs:34
fn main() {
    let mut sp;
    let mut v = vec![1i32, 2, 3, 4];
    sp = v.splice(1..3, 10..20);
    let _ = sp.next();
}
