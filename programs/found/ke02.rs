// Both debug and release: rustc rejects E0506 for changing r during the inner comparison, Tovi accepts.
fn main() {
    let mut r = &1;
    let _ = (r == { r = &2; &2 }) == true;
}
