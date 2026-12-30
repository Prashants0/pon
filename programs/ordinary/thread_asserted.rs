use std::panic::{AssertUnwindSafe, catch_unwind};
fn main() {
    let mut n = 0;
    let direct = AssertUnwindSafe(|| 2);
    println!("{}", direct());
    let f = AssertUnwindSafe(|| {
        n += 1;
        n
    });
    println!("{}", catch_unwind(f).unwrap());
    let mut x = AssertUnwindSafe(4);
    x.0 += 3;
    println!("{} {} {:?}", x.0, *x, x);
    let AssertUnwindSafe(k) = x;
    println!("{}", k);
}
