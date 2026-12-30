// What a lock in a `static` gives is printed.
use std::sync::Mutex;
static M: Mutex<i32> = Mutex::new(1);
fn main() {
    println!("{}", M.lock().unwrap());
}
