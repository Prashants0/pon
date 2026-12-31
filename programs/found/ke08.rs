// Both debug and release: rustc prints ab, Tovi rejects borrowed-too-short even though the closure captures nothing.
fn apply<'a, F: Fn() -> &'a str + 'static>(s: &'a str, f: F) {
    println!("{}{}", s, f());
}
fn main() {
    let s = String::from("a");
    apply(&s, || "b");
}
