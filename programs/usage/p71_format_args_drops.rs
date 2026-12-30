use std::fmt;
struct T(String); impl Drop for T { fn drop(&mut self) { println!("drop {}", self.0) } } impl fmt::Display for T { fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result { f.write_str(&self.0) } }
fn t(s: &str) -> T { println!("make {s}"); T(s.into()) }
fn show(a: fmt::Arguments) { println!("show"); println!("{a}") }
fn pair() -> impl fmt::Display + fmt::Debug { fmt::from_fn(|f| f.write_fmt(format_args!("{}-{}", 1, 2))) }
struct L(Vec<i32>); impl fmt::Display for L { fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result { let inner = fmt::from_fn(|f| f.debug_list().entries(&self.0).finish()); write!(f, "L{inner}{inner:?}") } }
fn main() {
    show(format_args!("{} {}", t("a"), t("b"))); println!("--");
    let a = format_args!("{} {}", t("c"), 1); println!("{a}"); println!("--");
    { let b = Some(format_args!("{}", t("d"))); println!("{}", b.unwrap()); println!("in"); } println!("--");
    let _ = format_args!("{}", t("e")); println!("--"); let _x = format_args!("{}", t("f")); println!("--"); format_args!("{}", t("g")); println!("--");
    match format_args!("{}", t("h")) { q => println!("{q}") } println!("--");
    println!("{} {:?} {:>9}|", pair(), pair(), pair()); println!("{}", L(vec![1, 2])); println!("{}", fmt::from_fn(|f| write!(f, "{:>5}|{:?}", f.width().unwrap_or(9), "q")));
    let words = ["a", "b"]; println!("{}", fmt::from_fn(|f| { for (i, w) in words.iter().enumerate() { if i > 0 { f.write_str(", ")? } write!(f, "{w}")? } Ok(()) }));
}
