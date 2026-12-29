// `as_ref` on a `Vec` with nothing that says into what.
trait Q { fn as_ref(&mut self)->i32 { 99 } }
impl Q for Vec<i32> {}
fn main() {
    let mut v = vec![1i32];
    let _ = v.as_ref();
}
