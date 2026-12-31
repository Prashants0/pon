// MEDIUM: Valid Rust refused on raw-pointer / usize `as` casts when the target pointee holds lifetimes.
// crates/tovi_front/src/flow.rs:881-884 calls `self.relate(source, r, t, false, at)` even when `!self.is_ref(a)`:
// 1. Casting `usize` or `*const u8` or `*const (&str, &str)` to `*const &str` hits regions.rs:115
//    (`error[unsupported]: the lifetimes in these types are too involved`) because region counts differ.
// 2. Casting `*const &'a str as *const &'static str` (or `*mut &'a str as *const &'static str`) fails with
//    `error[wrong-lifetime]`, whereas rustc allows changing pointee lifetimes in raw-to-raw `as` casts
//    (just as `.cast::<&'static str>()` already does).
// Run: S/tmpq/at/cmp.sh TOVI za11.rs
fn widen_const<'a>(p: *const &'a str) -> *const &'static str { p as *const &'static str }
fn widen_mut<'a>(p: *mut &'a str) -> *const &'static str { p as *const &'static str }
fn main() {
    let s: &str = "hello";
    let addr: usize = (&s as *const &str) as usize;
    let p_from_usize: *const &str = addr as *const &str;
    let raw_u8: *const u8 = p_from_usize as *const u8;
    let p_from_u8: *const &str = raw_u8 as *const &str;
    let null_ref: *const &str = 0usize as *const &str;
    let pair: (&str, &str) = ("ab", "cd");
    let p_first: *const &str = (&pair as *const (&str, &str)) as *const &str;
    let p_back: *const (&str, &str) = p_first as *const (&str, &str);
    let _ = (widen_const(p_from_usize), widen_mut(p_from_usize.cast_mut()));
    println!("{} {} {} {} {}", unsafe { *p_from_usize }, unsafe { *p_from_u8 }, null_ref.is_null(), unsafe { (*p_back).0 }, unsafe { (*p_back).1 });
}
