// `&raw mut` as an argument.
fn f(p: *mut i32) {
    unsafe { *p += 1 }
}
fn main() {
    let mut x = 1;
    f(&raw mut x);
    println!("{x}");
}
