// Both debug and release: rustc rejects E0597 (`Some` passed to `Fn(&'a str) -> Option<&'b str>` when 'a != 'b), Tovi accepts; tovi55 does it too.
fn apply<'a, 'b, F: Fn(&'a str) -> Option<&'b str>>(a: &mut &'a str, b: &mut &'b str, f: F) {
    if let Some(x) = f(*a) { *b = x; }
}
fn main() {
    let s1 = String::from("a");
    let mut r1: &str = &s1;
    { let s2 = String::from("b"); let mut r2: &str = &s2; apply(&mut r1, &mut r2, Some); }
    println!("{}", r1);
}
