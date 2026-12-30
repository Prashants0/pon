// A `fmt` that gives an error while a panic makes its message: Rust shows what there was by then and goes on. And
// `panicking()` is true there.
use std::fmt;
struct A;
impl fmt::Display for A { fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result { println!("in fmt {}", std::thread::panicking()); f.write_str("part")?; Err(fmt::Error) } }
impl fmt::Debug for A { fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result { f.write_str("half")?; Err(fmt::Error) } }
impl PartialEq for A { fn eq(&self, _: &A) -> bool { false } }
fn say(f: fn()) {
    let e = std::panic::catch_unwind(f).unwrap_err();
    println!("{:?} {:?} {}", e.downcast_ref::<String>(), e.downcast_ref::<&str>(), std::thread::panicking());
}
fn main() {
    say(|| panic!("a {} b", A));
    say(|| assert!(1 > 2, "a {} b", A));
    say(|| assert_eq!(1, 2, "a {} b", A));
    say(|| assert_eq!(A, A));
    say(|| assert_eq!(A, A, "with {}", 1));
    say(|| { Err::<i32, A>(A).unwrap(); });
    say(|| { format_args!("a {} b", A).to_string(); });
    say(|| { A.to_string(); });
}
