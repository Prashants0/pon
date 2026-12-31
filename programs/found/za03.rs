// HIGH: Wrong accept — lifetime laundering across raw-pointer cast, coercion, and dereference.
// crates/tovi_front/src/flow.rs:810 returns NO (empty regions) for K::Raw (PTR_CAST and PTR_REF),
// dropping all lifetime regions inside the pointee type so &'a str becomes &'static str.
// rustc --edition 2024 refuses every function below with "lifetime may not live long enough".
// Run: S/tmpq/at/cmp.sh TOVI za03.rs
fn launder_cast<'a>(r: &'a &'a str) -> *const &'static str { r as *const _ }
fn launder_coerce<'a>(r: &'a str) -> *const &'static str { let p: *const &str = &r; p }
fn launder_deref_const<'a>(p: *const &'a str) -> &'static str { unsafe { *p } }
fn launder_deref_mut<'a>(p: *mut &'a str) -> &'static str { unsafe { *p } }

fn main() {
    let s = String::from("short");
    let r: &str = s.as_str();
    let p1 = launder_cast(&r);
    let p2 = launder_coerce(r);
    let _ = (p1, p2, launder_deref_const(p1), launder_deref_mut(p1.cast_mut()));
}
