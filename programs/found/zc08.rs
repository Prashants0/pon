// WRONG REFUSE: passing `&mut` to a generic function whose return type is
// expected to be `*const T` or `*mut T` (`let p: *const i32 = id(m);`) moves `m`
// instead of reborrowing it, unlike `let r: &i32 = id(m);` which Tovi accepts.
// Compare: rustc --edition 2024 accepts (prints `1 1`); tovi refuses with borrow-conflict / use-after-move.
fn id<T>(x: T) -> T { x }
fn main() {
    let mut x = 1i32;
    let m = &mut x;
    let r = &*m;
    let p: *const i32 = id(m);
    println!("{} {}", *r, unsafe { *p });
}
