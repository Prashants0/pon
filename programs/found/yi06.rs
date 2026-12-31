// Fault (Low): help texts of 0a32a0a3 name a replacement that means something else in Rust, or does not compile:
// 1. `debug_assert!`: "use `assert!`": that also runs in --release (this program: rustc -O prints 0, with `assert!` 1).
// 2. `#[cfg(..)]` before a statement or an arm of a match: "leave it out": then the code is there always (check.rs item.rs, pattern.rs).
// 3. `Option::as_mut_slice`: "use `&mut x[..]`": an Option has no index (rust_names.rs `method_help`; right for arrays only).
// 4. `std::slice::from_ref(x)`: "use `&[x][..]`": moves or copies x into a temporary, so it cannot be returned (E0515).
// 5. `leak`: "leave it out": it gives a `&'static mut`, which what stands before it does not (E0308).
// 6. `x.push(1)` through DerefMut: "call `.deref().push(..)`": it must be `.deref_mut()` (E0596), and both need `use std::ops::..`.
// 7. `try_reserve`: "use `.reserve(..)`": that gives no Result and panics where `try_reserve` gives an Err.
// 8. enum without variants: "use `Infallible`": Tovi then refuses `match e {}` and `let Ok(x) = r;`, which such an enum is for.
// 9. `T: LowerHex`: "use Display / Debug instead": prints another number.
// 10. `seek`, `std::io::Seek`: "seeking is not supported": wrong as soon as this is merged with tovi-std-files.
// Place: crates/tovi_front/src/rust_names.rs `lacking_help` and `method_help`, parse.rs, item.rs, check.rs:2783.
// How to see it: tovi check yi06.rs
fn main() {
    let mut n = 0;
    debug_assert!({ n += 1; n > 0 });
    println!("{n}");
}
