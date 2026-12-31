// Both debug and release: rustc rejects E0597 (`Peekable` holds an item whose `drop` reads freed text), Tovi accepted.
struct Loud<'a>(&'a String);
impl Drop for Loud<'_> { fn drop(&mut self) { println!("{}", self.0) } }
fn main() {
    let mut p;
    let s = vec![String::from("a longer text on the heap"), String::from("b")];
    p = s.iter().map(|x| Loud(x)).peekable();
    p.peek();
}
