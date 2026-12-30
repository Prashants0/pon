use std::any::Any;
fn kind(e: &Box<dyn Any + Send>) -> String { if let Some(s) = e.downcast_ref::<&str>() { format!("str {s:?}") } else if let Some(s) = e.downcast_ref::<String>() { format!("String {s:?}") } else { "other".into() } }
fn t(n: &str, f: impl FnOnce() + Send + 'static) { let e = std::thread::spawn(f).join().unwrap_err(); println!("{n}: {}", kind(&e)); }
const K: &str = "k";
fn main() {
 t("1", || panic!("{}", "x")); t("2", || panic!("{}", 1)); t("3", || panic!("{}", 'c')); t("4", || panic!("a{}", true)); t("5", || panic!("a{}", 'c')); t("6", || panic!("a{}", 5u8)); t("8", || panic!("a{}", ("b")));
 t("9", || panic!("a{:?}", "b")); t("10", || panic!("a{:3}", 1)); t("11", || panic!("a{}{}", 1, "z")); t("12", || panic!("a{}{}", 1, 'z')); t("13", || panic!("a{}", -1)); t("14", || panic!("a{}", 1.5)); t("15", || panic!("a{}", K)); t("16", || panic!("a{K}")); t("17", || panic!("a{0}{0}", "q"));
 t("18", || panic!("{}", K)); t("19", || { let s = "loc"; panic!("{}", s) }); t("20", || { let s = "loc"; panic!("{s}") }); t("21", || assert!(1 > 2, "m {}", "n")); t("22", || assert!(1 > 2, "{}", "n")); t("23", || unreachable!("a{}", "b")); t("24", || todo!("a{}", 1)); t("25", || unimplemented!("a{}", 1)); t("26", || unreachable!("{}", "b"));
 t("27", || { let n = 1; unreachable!("q{n}") }); t("28", || panic!("a{:x}", 10)); t("29", || panic!("a{}", 0x10)); t("30", || panic!("")); t("31", || panic!("{}", "")); t("32", || panic!("{{}}{}", r"raw\n")); t("33", || panic!("{}", K.len())); t("34", || { let x: Option<i32> = None; x.expect(&format!("e{}", 1)); }); t("35", || panic!("{}", String::from("s"))); t("36", || panic!("{}{}", "", ""));
}
