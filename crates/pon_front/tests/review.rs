//! Sizes of chosen types beside those of rustc.
mod common;
use common::*;
use std::process::Command;
#[test]
fn chosen() {
    let base = ["bool", "char", "u8", "u16", "u32", "u64", "u128", "f32", "f64", "()", "usize", "&'static u8", "&'static str", "&'static [()]", "&'static [u8]", "&'static dyn T", "&'static mut u8", "Box<u8>", "Box<[u8]>", "Box<str>", "Box<dyn T>", "Vec<u8>", "String", "Rc<u8>", "Weak<u8>", "Rc<str>", "fn()", "Ordering", "NonZeroU8", "NonZeroU32", "NonZeroI64", "NonZeroUsize", "NonZeroU128", "Infallible", "Void", "One", "Two", "R8", "R16", "R64", "Far", "Pay", "Deep", "Cell<bool>", "RefCell<bool>", "Cell<&'static u8>", "VecDeque<u8>", "HashMap<u8, u8>", "BTreeMap<u8, u8>", "RangeInclusive<u8>", "Range<u8>", "ParseIntError", "Duration", "[bool; 0]", "[bool; 3]", "[char; 2]", "[u64; 0]", "[Void; 0]", "[Void; 2]"];
    let forms = ["{}", "Option<{}>", "Option<Option<{}>>", "Option<Option<Option<Option<{}>>>>", "Result<{}, ()>", "Result<{}, u8>", "Result<{}, Void>", "Result<u64, {}>", "Result<{}, {}>", "({}, u8)", "Option<({}, u8)>", "Option<(u8, {}, u32)>", "Option<[{}; 2]>", "Tri<{}>", "Option<Tri<{}>>", "Bi<{}, bool>", "Bi<u16, {}>", "Bi<{}, {}>", "Bi<Option<{}>, Tri<{}>>"];
    let mut d = String::from("use std::{rc::*, cell::*, num::*, cmp::Ordering, convert::Infallible, collections::*, ops::*, time::Duration}; trait T {} type Void = Infallible; enum One { A } enum Two { A, B } #[repr(u8)] enum R8 { A = 3, B = 255 } #[repr(u16)] enum R16 { A, B } #[repr(u64)] enum R64 { A } enum Far { A = 1000, B = -5 } #[repr(u8)] enum Pay { A(u32), B(bool) } enum Deep { A(Two, u8), B(Option<char>), C, D(u8) } enum Tri<X> { A(X), B, C(u8) } enum Bi<X, Y> { A(X, Y), B(Y), C(X), D(bool, X) }\n");
    let mut names = vec![];
    for f in forms { for b in base { let t = f.replace("{}", b); d += &format!("struct W{}({t});\n", names.len()); names.push(t) } }
    let dir = temp_dir("review");
    // What Pon does not know is left out.
    let p = match compile(&format!("{d}fn main() {{}}")) { Ok(p) => p, Err(e) => { panic!("REFUSED {}", format!("{e:?}").chars().take(900).collect::<String>()) } };
    let rust = format!("#![allow(warnings)]\n{d}fn main() {{ for (s, a) in [{}] {{ println!(\"{{s}} {{a}}\") }} }}", (0..names.len()).map(|i| format!("(size_of::<W{i}>(), align_of::<W{i}>())")).collect::<Vec<_>>().join(", "));
    let (file, to) = (dir.join("r.rs"), dir.join("r"));
    std::fs::write(&file, rust).unwrap();
    let made = Command::new("rustc").args(["--edition", "2024", "-Awarnings", "-o"]).arg(&to).arg(&file).output().unwrap();
    assert!(made.status.success(), "{}", String::from_utf8_lossy(&made.stderr));
    let out = String::from_utf8(Command::new(&to).output().unwrap().stdout).unwrap();
    let mut n = 0;
    for ((i, t), l) in names.iter().enumerate().zip(out.lines()) {
        let o = pon_front::laid_out(&format!("W{i}"), &p.sigs).map_or("none".into(), |o| format!("{} {}", o.0, o.1));
        if o != l { n += 1; println!("SIZE {t}: rustc {l}, pon {o}") }
    }
    println!("SIZES {} types, {n} not the same", names.len());
}
