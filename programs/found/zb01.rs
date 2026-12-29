// Kind: crash (SIGBUS, exit 138 in debug and in --release with PON_SYSTEM_MALLOC=1)
// Severity: critical (heap buffer over-read on valid Rust)
// rustc --edition 2024 (debug and -O): accepts and prints `20000004` (exit 0).
// pon55: crashes with SIGBUS (exit 138) in debug (and in --release under PON_SYSTEM_MALLOC=1;
// plain --release reads 20 MB out-of-bounds inside the 128 MB slab window without trapping).
// Source: crates/pon_front/src/std.pon (`Vec::into_boxed_slice`, `Box<[T]>::into_vec`) and
// crates/pon_front/src/shared.pon (`shared_list`). `Box<[()]>::into_vec()` puts a non-null 16-byte
// allocation with `cap = 4` into `Vec<()>`; subsequent `push(())` sees `elem_size::<()>() == 0` and
// never reallocates; `Rc::from(v)` then calls `shared_list(ptr, len)` which runs
// `if from != 0 { memcpy(two[0], from, len * step::<T>()) }` with `step::<()>() == 1`, reading 20 MB
// past the 16-byte heap block.
use std::rc::Rc;

fn main() {
    let b: Box<[()]> = vec![(); 4].into_boxed_slice();
    let mut v = b.into_vec();
    for _ in 0..20_000_000 {
        v.push(());
    }
    let r: Rc<[()]> = Rc::from(v);
    println!("{}", r.len());
}
