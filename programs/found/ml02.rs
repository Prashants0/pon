// HIGH (wrong accept): `where BogusType: ?Sized` (and `where BogusType: 'static`) accepted by tovi (prints 1 in debug & --release); rustc rejects with E0425 (`cannot find type BogusType`). crates/tovi_front/src/written.rs:1076-1084
fn f<T>(x: T) -> T
where
    BogusType: ?Sized,
{
    x
}
fn main() {
    println!("{}", f(1));
}
