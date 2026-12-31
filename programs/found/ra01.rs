// CRITICAL (use-after-free): Flow::meet ignores Type::Named type aliases in impl headers.
// rustc --edition 2024 refuses (E0597). tovi36 accepts (debug and --release) and prints clobbered freed heap ("ZZZZ...").
type StaticStr = &'static str;
trait Escape { fn esc(self) -> &'static str; }
impl Escape for StaticStr { fn esc(self) -> &'static str { self } }
fn leak() -> &'static str {
    let s = String::from("dangling_alias_str_1234567890");
    Escape::esc(s.as_str())
}
fn main() {
    let r = leak();
    let _clobber = vec![String::from("ZZZZZZZZZZZZZZZZZZZZZZZZZZZZZ"); 100];
    println!("{}", r);
}
