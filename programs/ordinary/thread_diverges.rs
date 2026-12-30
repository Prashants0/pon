use std::panic::{catch_unwind, panic_any, resume_unwind};
fn get(flag: bool) -> usize {
    if flag { panic_any(42) } else { 4 }
}
fn main() {
    let e = catch_unwind(|| get(true)).unwrap_err();
    let x = catch_unwind(|| -> usize {
        let r = catch_unwind(|| get(true));
        match r {
            Ok(x) => x,
            Err(e) => resume_unwind(e),
        }
    });
    println!(
        "{:?} {:?}",
        e.downcast_ref::<i32>(),
        x.unwrap_err().downcast_ref::<i32>()
    );
}
