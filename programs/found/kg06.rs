// Both debug and release: rustc rejects E0597 (`str::trim` passed to `Fn(&'a str) -> &'b str` when 'a != 'b), Tovi accepts; tovi55 does it too.
fn apply<'a, 'b, F: Fn(&'a str) -> &'b str>(a: &mut &'a str, b: &mut &'b str, f: F) { *b = f(*a); }
fn main() {
    let s1 = String::from("a");
    let mut r1: &str = &s1;
    { let s2 = String::from("b"); let mut r2: &str = &s2; apply(&mut r1, &mut r2, str::trim); }
    println!("{}", r1);
}
