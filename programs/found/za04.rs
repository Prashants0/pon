// HIGH: Internal compiler error (panic at crates/tovi_front/src/lower.rs:1125:33) on valid Rust.
// Passing &x or &mut x directly to a function or method taking *const T or *mut T (when x has not
// already had its address fixed) crashes with "live place Locals(0) has no address", because
// check.rs:3144 sets `self.brief = a` (skipping fix_address in reference()) and coerce() wraps K::Ref
// in K::Raw(PTR_CAST) without calling fix_address.
// Run: S/tmpq/at/cmp.sh TOVI za04.rs
fn read_ptr(p: *const i32) -> i32 { unsafe { *p } }
fn bump_ptr(p: *mut i32) { unsafe { *p += 1; } }
struct S;
impl S { fn take(&self, p: *const i32) -> i32 { unsafe { *p } } }

fn main() {
    let x = 5;
    let mut y = 10;
    bump_ptr(&mut y);
    println!("{} {} {}", read_ptr(&x), y, S.take(&x));
}
