// Both debug and release: rustc prints a, Pon rejects borrowed-too-short for the callback argument.
fn apply<'a, F: Fn(&'a str) + 'static>(s: &'a str, f: F) { f(s); }
fn main() {
    let s = String::from("a");
    apply(&s, |x| println!("{}", x));
}
