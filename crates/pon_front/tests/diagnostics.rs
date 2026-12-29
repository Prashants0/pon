//! Codes, exact ranges and fixes of diagnostics.
mod common;
use common::*;
use pon_front::{Prim, Type};

/// In each source `«` and `»` surround the text of every expected error, in
/// order of position. `fixed` is the source after applying every offered fix
/// ("" if there is none, "!" to not look), and must then compile.
#[track_caller]
fn check(marked: &str, codes: &[&str], fixed: &str) {
    let mut src = String::new();
    let mut ranges: Vec<(u32, u32)> = vec![];
    for c in marked.chars() {
        match c {
            '«' => ranges.push((src.len() as u32, 0)),
            '»' => ranges.iter_mut().rev().find(|r| r.1 == 0).unwrap().1 = src.len() as u32,
            c => src.push(c),
        }
    }
    let diags = match compile(&src) { Ok(_) => panic!("accepted: {src}"), Err(d) => d };
    let got: Vec<_> = diags.iter().map(|d| (d.code, d.start, d.end)).collect();
    let want: Vec<_> = codes.iter().zip(&ranges).map(|(c, r)| (*c, r.0, r.1)).collect();
    assert_eq!(got, want, "\n{src}\n{diags:#?}");
    assert_eq!(codes.len(), ranges.len(), "one code for each marked range");
    let mut out = src.clone();
    let mut fixes: Vec<_> = diags.iter().filter_map(|d| d.fix.as_ref()).collect();
    fixes.sort_by_key(|f| std::cmp::Reverse(f.start));
    for f in fixes { out = apply(&out, f) }
    if fixed == "!" {
    } else if fixed.is_empty() {
        assert!(diags.iter().all(|d| d.fix.is_none()), "unexpected fix: {diags:#?}");
    } else {
        assert_eq!(out, fixed);
        if let Err(d) = compile(&out) { panic!("the fixed program is rejected: {out}\n{d:#?}") }
    }
}

#[test]
fn names() {
    check("fn f(count: i32) -> i32 { «cuont» + 1 }", &["unknown-variable"], "fn f(count: i32) -> i32 { count + 1 }");
    check("fn f(total: i32) -> i32 { «Total» }", &["unknown-variable"], "fn f(total: i32) -> i32 { total }");
    check("fn f(aab: i32, aac: i32) -> i32 { «aad» }", &["unknown-variable"], "");
    check("fn f() { let mut value = 1; «valeu» = 2; }", &["unknown-variable"], "fn f() { let mut value = 1; value = 2; }");
    check("fn f(value: i32) { println!(\"{«valu»}\"); }", &["unknown-variable"], "fn f(value: i32) { println!(\"{value}\"); }");
    check("fn helper() {} fn f() { «helpr»(); }", &["unknown-function"], "fn helper() {} fn f() { helper(); }");
    check("fn f() { «nothing»(1); }", &["unknown-function"], "");
    check("fn f() { { let a = 1; } «a»; }", &["unknown-variable"], "");
    check("fn f() -> i32 { let x = 1; «x»(2) }", &["not-a-function"], "");
    check("fn f(x: i32) -> i32 { x.«wrapping_ad»(2) }", &["unknown-method"], "fn f(x: i32) -> i32 { x.wrapping_add(2) }");
    check("fn a() {} fn «a»() {}", &["duplicate-name"], "");
    check("fn f(a: i32, «a»: i32) {}", &["duplicate-name"], "");
}

/// Two types with the same name do not look the same in a message.
#[test]
fn same_names() {
    let says = |src: &str, text: &str| { let d = compile(src).map(|_| ()).unwrap_err(); assert_eq!(d[0].message, text, "{src}") };
    says("mod a { pub struct X; } mod b { pub struct X; } fn main() { let x: a::X = b::X; }", "expected `a::X`, found `b::X`");
    says("mod a { pub struct X; } struct X; fn main() { let x: a::X = X; }", "expected `a::X`, found `X`");
    says("mod a { pub mod c { pub struct X; } } mod b { pub mod c { pub struct X; } } fn main() { let x: Vec<a::c::X> = vec![b::c::X]; }", "expected `a::c::X`, found `b::c::X`");
    says("mod a { pub struct X; } mod b { pub struct Y; } fn main() { let x: a::X = b::Y; }", "expected `X`, found `Y`");
    says("struct Ordering; fn main() { let x: Ordering = 1.cmp(&2); }", "expected `Ordering`, found `std::cmp::Ordering`");
    says("use std::rc::Rc; fn main() { let x: i32 = Rc::new(true); }", "expected `i32`, found `Rc<bool>`");
}

#[test]
fn mutability_and_initialisation() {
    check("fn f() { let x = 1; «x = 2»; }", &["missing-mut"], "fn f() { let mut x = 1; x = 2; }");
    check("fn f(x: i32) { «x += 2»; x = 3; }", &["missing-mut"], "fn f(mut x: i32) { x += 2; x = 3; }");
    check("fn f() { let x: i32; loop { «x = 1»; } }", &["missing-mut"], "fn f() { let mut x: i32; loop { x = 1; } }");
    check("fn f(c: bool) -> i32 { let x; if c { x = 1; } «x» }", &["uninitialised"], "");
    check("fn f() -> i32 { let x: i32; let y = «x» + 1; x + y }", &["uninitialised"], "");
    check("fn f() { let «x»; }", &["unknown-type"], "");
}

#[test]
fn types() {
    check("fn f(a: i32, b: i64) -> i64 { b + «a» }", &["type-mismatch"], "fn f(a: i32, b: i64) -> i64 { b + (a as i64) }");
    check("fn f(a: i32) -> u64 { «a + 1» }", &["type-mismatch"], "fn f(a: i32) -> u64 { (a + 1) as u64 }");
    check("fn g(a: u32) {} fn f(a: usize) { g(«a») }", &["type-mismatch"], "fn g(a: u32) {} fn f(a: usize) { g(a as u32) }");
    check("fn f(a: u32) -> i32 { if a > 1 { 5 } else { println!(); «a» } }", &["type-mismatch"], "fn f(a: u32) -> i32 { if a > 1 { 5 } else { println!(); a as i32 } }");
    check("fn f(a: i32) -> bool { «a» }", &["type-mismatch"], "");
    check("fn f(a: i32) -> bool { «a as bool» }", &["bad-cast"], "fn f(a: i32) -> bool { (a != 0) }");
    check("fn f(a: bool) -> bool { «-a» }", &["bad-operator"], "fn f(a: bool) -> bool { !a }");
    check("fn f(a: u32) -> u32 { «-a» }", &["bad-operator"], "");
    check("fn f() -> i32 { 1.«wrapping_add»(2) }",
        &["ambiguous-integer"], "fn f() -> i32 { 1i32.wrapping_add(2) }");
    check("fn f() -> i32 { let x = 1; x.«wrapping_add»(2) }", &["ambiguous-integer"], "fn f() -> i32 { let x: i32 = 1; x.wrapping_add(2) }");
    check("fn f(a: i32) { if «a = 1» {} }", &["assignment-in-condition"], "fn f(a: i32) { if a == 1 {} }");
    check("fn f(a: i32) -> i32 { if a > 1 { «true» } else { a } }", &["type-mismatch"], "");
    check("fn f(a: i32) -> i32 { «if a > 1 { 5 }» }", &["missing-else"], "");
    check("fn f(a: i32) -> i32 { a + 1; «}»", &["missing-return"], "fn f(a: i32) -> i32 { a + 1 }");
    check("fn f(a: i32) -> i32 { println!(\"{a}\"); «}»", &["missing-return"], "");
    check("fn f(a: i32) -> i32 { «return»; }", &["missing-return-value"], "");
    check("fn f() -> i32 { «2147483648» }", &["literal-out-of-range"], "");
    check("fn g(a: i32) {} fn f() { «g(1, 2)» }", &["wrong-argument-count"], "");
}

#[test]
fn syntax() {
    check("fn f() { let x = 1«» let y = 2; }", &["missing-semicolon"], "fn f() { let x = 1; let y = 2; }");
    check("fn f() { let mut x = 1; x = 2«»\n f() }", &["missing-semicolon"], "fn f() { let mut x = 1; x = 2;\n f() }");
    check("fn f(a: i32) -> bool { a as u32 «<» 5 }", &["cast-before-less-than"], "fn f(a: i32) -> bool { (a as u32) < 5 }");
    check("fn f(a: i32) -> bool { a«<-»1 }", &["syntax"], "fn f(a: i32) -> bool { a< -1 }");
    check("fn f(a: i32) -> bool { «1 < a < 3» }", &["chained-comparison"], "");
    check("fn f() { let mut a = 1; a«++»; }", &["no-step-operator"], "fn f() { let mut a = 1; a += 1; }");
    check("fn f() -> bool { { 1 } «==» 1 }", &["syntax"], "fn f() -> bool { ({ 1 }) == 1 }");
    check("fn f() { println!(\"a«}»\"); }", &["format-string"], "fn f() { println!(\"a}}\"); }");
    check("fn f() { «println!(\"{} {}\", 1)»; }", &["format-arguments"], "");
    check("fn f() { println!(\"a«\\q»\"); }", &["bad-escape"], "");
    check("fn f() -> i32 { i32::«DIGITS» }", &["unsupported"], "");
    check("fn f() { let x = 1; «/// doc»\n }", &["doc-comment"], "fn f() { let x = 1; // doc\n }");
}

#[test]
fn structs_arrays_references_and_decimals() {
    for (table, between) in [(include_str!("diagnostics.txt"), " | "), (include_str!("diagnostics_choices.txt"), " ¦ ")] {
        for l in table.lines().filter(|l| !l.starts_with("//")) {
            let mut parts = l.split(between);
            let (codes, marked) = (parts.next().unwrap(), parts.next().unwrap());
            check(marked, &codes.split(',').collect::<Vec<_>>(), parts.next().unwrap_or(""));
        }
    }
}

#[test]
fn kept_borrows_are_explained() {
    for (src, message) in [
        ("fn f() {\n let mut v = vec![1];\n let first = &v[0];\n v.push(2);\n println!(\"{first}\");\n}",
            "`v` cannot be changed here, because `&v[0]` is borrowed on line 3 and used again through `first` on line 5"),
        ("fn f(mut v: Vec<i32>) {\n for x in &v {\n  if *x == 1 { v.push(2); }\n }\n}",
            "`v` cannot be changed here, because `v` is borrowed by the loop on line 2 until it ends"),
        ("fn f(v: Vec<i32>) {\n let r = &v;\n let w = v;\n println!(\"{r:?} {w:?}\"); }",
            "`v` cannot be moved here, because `&v` is borrowed on line 2 and used again through `r` on line 4"),
        ("fn f(v: &mut Vec<i32>) -> &i32 {\n let r = &v[0];\n v[1] = 2;\n r }",
            "`v` cannot be changed here, because `&v[0]` is borrowed on line 2 and may be returned"),
        ("fn a() {}\nfn f() {\n let r;\n {\n  let s = String::new();\n  r = &s;\n }\n println!(\"{r}\"); }",
            "`s` does not live long enough: it goes away at the end of the block it is declared in, but is borrowed here and used again through `r` on line 8; declare it further out"),
    ] {
        let d = compile(src).err().unwrap_or_else(|| panic!("accepted {src}"));
        assert_eq!(d.iter().map(|d| &d.message[..]).collect::<Vec<_>>(), [message], "{src}");
    }
}

#[test]
fn several_independent_errors() {
    check("fn f(a: i32, count: u64) -> i32 {
        let b: bool = «a»;
        let c = «missing» + 1;
        let d = c * 2;
        let e = 1;
        println!(\"{}\", «{}»);
        while «a» { }
        a.wrapping_add(«count + 1») + «3000000000»
    }",
        &["type-mismatch", "unknown-variable", "not-printable", "type-mismatch", "type-mismatch", "literal-out-of-range"], "!");
    check("fn f(a: i32) -> i32 { let b = 1; «b = 2»; «a = 3»; let c = a«» let d = c; d; «}»",
        &["missing-mut", "missing-mut", "missing-semicolon", "missing-return"],
        "fn f(mut a: i32) -> i32 { let mut b = 1; b = 2; a = 3; let c = a; let d = c; d }");
}

#[test]
fn no_follow_on_errors() {
    check("use std::rc::Rc; struct User { name: «Rc<dyn std::any::Any>», age: u32 } struct Db { users: Vec<User>, best: Option<u32> } fn oldest(db: &Db) -> u32 { db.users.iter().map(|u| u.age).max().unwrap_or(0) } fn find(db: &Db, i: usize) -> u32 { db.users.get(i).map(|u| u.age).unwrap_or(1) } fn take(db: &mut Db) -> u32 { db.best.take().unwrap_or(2) } fn main() { let mut db = Db { users: vec![User { name: Rc::new(3), age: 3 }], best: None }; println!(\"{} {} {}\", oldest(&db), find(&db, 0), take(&mut db)); }", &["unsupported"], "");
    check("struct S { w: u16 } fn f(s: S) { let _ = s.«size»().min(4); let x = s.«size»(); let _ = x.max(1); }", &["unknown-method", "unknown-method"], "!");
    // One mistake, used many times.
    check("fn f() -> i32 { let a = «b»; let c = a + 1; if a > c { return a; } a.wrapping_add(c) }", &["unknown-variable"], "");
    check("fn f() -> i32 { let a = \"s\"; let c = «-a»; c + 1 }", &["bad-operator"], "");
    check("fn f() -> i32 { let a = «g»(1); a }", &["unknown-function"], "");
    check("fn f() -> i32 { let a: «f16» = 1.0; let b: i32 = a; b }", &["unsupported"], "");
    check("fn f(c: bool) -> i32 { let a = if c { «b» } else { 1 }; a }", &["unknown-variable"], "");
    check("fn f(x: i32) -> i32 { let a = x * «z»; let b: bool = a; 1 }", &["unknown-variable"], "");
}

#[test]
fn unsupported_features_are_named() {
    for (src, word) in [
        ("fn f() { let a = 1.0f16; }", "f16"),

        ("fn f() { let a = const { 5 + 1 }; }", "`const`"),
        ("#[track_caller] fn f() {}", "#[test]"),
        ("fn f() { println!(\"{:x?}\", 1); }", "{:x?}"),
        ("fn f(v: &Vec<i32>) -> usize { v.capacity() }", "capacity"),
        ("fn f() { let a = c\"x\"; }", "C strings"),
    ] {
        let d = compile(src).err().unwrap_or_else(|| panic!("accepted {src}"));
        assert!(d.iter().any(|d| d.code == "unsupported" && d.message.contains(word)), "{src}: {d:?}");
    }
}

#[test]
fn unsupported_refusals_give_help() {
    for (src, help) in [
        ("fn f() { let _ = unsafe { 1 }; }", "no unsafe code"),
        ("fn f(p: *const i32) { let _ = p; }", "use `&T`"),
        ("async fn f() -> i32 { 1 }", "synchronous functions"),
        ("extern \"C\" fn f() -> i32 { 1 }", "no FFI or C ABI"),
        ("#![allow(unused)]\nfn f() {}", "put `#[allow(..)]` on each item"),
        ("#[deny(unused)] fn f() {}", "other attributes have no replacement"),
        ("fn f(#[allow(unused)] x: i32) {}", "move `#[allow(..)]` to the enclosing function"),
        ("struct S { #[inline] a: i32 }", "other attributes have no replacement"),
        ("#[derive(Serialize)] struct S(i32);", "write an `impl` by hand"),
        ("use std::sync::Arc; fn f() { let _ = Arc::new(1); }", "use `std::rc::Rc` instead"),
        ("use std::sync::Mutex; fn f() { let _ = Mutex::new(1); }", "use `std::cell::RefCell`"),
        ("fn f() { let _ = std::thread::spawn(|| 1); }", "run the work sequentially instead"),
        ("use std::borrow::Cow; fn f(c: Cow<str>) { let _ = c; }", "use an owned `String`"),
        ("fn f() -> usize { std::mem::size_of::<i32>() }", "there is no replacement"),
        ("use std::net::Ipv4Addr; fn f() { let _ = Ipv4Addr::LOCALHOST; }", "no replacement"),
        ("use std::pin::Pin; fn f() {}", "Pon has no `Pin`"),
        ("use std::any::Any; fn f(x: &dyn Any) { let _ = x; }", "use an `enum` or a `dyn` trait instead"),
        ("use std::collections::LinkedList; fn f() { let _: LinkedList<i32> = LinkedList::new(); }", "use `std::collections::VecDeque`"),
        ("fn f() { std::mem::forget(vec![1]); }", "there is no replacement"),
        ("fn f() { let _ = std::char::from_u32(65); }", "call `char::from_u32(..)` instead"),
        ("fn f<T: std::fmt::LowerExp>(x: T) { println!(\"{x:e}\"); }", "use a concrete type instead"),
        ("fn f() { debug_assert_eq!(1, 1); }", "no debug-only check"),
        ("fn f() { let _ = format_args!(\"{}\", 1); }", "use `format!`, `write!` or `writeln!` instead"),
        ("fn f() { let _ = include_str!(\"a.txt\"); }", "use a string literal or `std::fs::read_to_string` instead"),
        ("fn f() { let _ = cfg!(test); }", "no expression replacement"),
        ("fn f() { let _ = const { 1 + 2 }; }", "declare a `const NAME: T = ..;` item"),
        ("fn f() -> ! { panic!() }", "return `()` or the expected type"),
        ("fn f(v: &[i32]) -> impl Iterator<Item = impl Copy> { v.iter().copied() }", "use a concrete type"),
        ("fn f() { println!(\"{:x?}\", 1); }", "use `{:?}`"),
        ("use std::collections::HashMap; fn f(m: &HashMap<i32, i32>) -> usize { m.capacity() }", "leave it out"),
        ("fn f() { let _: Vec<i32> = Vec::from_iter([1]); }", "collect::<Vec<_>>()"),
        ("fn f() { let _ = Option::<i32>::None; }", "write `None` directly"),
        ("use std::ops::Deref; struct W(Vec<i32>); impl Deref for W { type Target = Vec<i32>; fn deref(&self) -> &Vec<i32> { &self.0 } } fn f(w: W) -> usize { w.len() }", "import `std::ops::Deref` or `DerefMut` and call `.deref().len(..)` or `.deref_mut().len(..)` instead"),
        ("enum E {}", "no direct replacement"),
        ("fn f(mut o: Option<i32>) { let _ = o.as_mut_slice(); }", "use `match` on the `Option` instead"),
        ("fn f(v: &mut Vec<i32>) { let _ = v.try_reserve(4); }", "fallible reservation is not supported"),
        ("fn f(v: Vec<i32>) { let _ = v.leak(); }", "no replacement"),
        ("fn f(x: &i32) { let _ = std::slice::from_ref(x); }", "no direct replacement"),
        ("struct P<T = i32>(T);", "remove `= ..` and write the type arguments"),
        ("trait T { type Item<X>; }", "put the parameter on the trait or method instead"),
        ("mod a { pub(in crate::a) fn f() {} }", "use `pub`, `pub(crate)`, `pub(super)`, or leave it private"),
        ("fn f(a:i32,b:i32,c:i32,d:i32,e:i32,g:i32,h:i32,i:i32,j:i32) {}", "group some parameters in a struct or tuple"),
        ("struct S<T>(T); impl S<i32> { fn f(&self) {} } impl S<u64> { fn f(&self) {} }", "give them different names or define a trait"),
        ("trait X { fn y(&self); } impl<'a> X for fn(&'a i32) -> i32 { fn y(&self) {} }", "wrap the function pointer in a tuple struct"),
        ("const A: [i32; 2] = [1, 2]; fn f(x: [i32; 2]) { match x { A => {}, _ => {} } }", "bind a variable and compare in a guard"),
    ] {
        let d = compile(src).err().unwrap_or_else(|| panic!("accepted {src}"));
        assert!(
            d.iter().any(|d| d.code == "unsupported" && d.message.contains(help) && !d.message.contains('\n')),
            "{src}: expected `{help}` in {d:?}",
        );
    }
}

#[test]
fn scanning_continues_after_errors() {
    check("type S = i32;\nfn ok() {}\nfn f(a: «*i32») {}\nstatic «mut» X: i32 = { 1 };\nfn ok2() {}\nfn «ok»() {}",
        &["unsupported", "unsupported", "duplicate-name"], "");
    check("fn a() «{» if true {\nfn b(x: «*i8») {}\nfn c() {}", &["unclosed-brace", "unsupported"], "");
    check("fn a() { println!(«\"»a); }\nfn b(x: «*i8») { println!(\"b\"); }", &["unclosed-string", "unsupported"], "");
    check("fn a() {} «}»\nfn b(x: «*i8») {}", &["unexpected-close-brace", "unsupported"], "");
}

#[test]
fn items_are_described_exactly() {
    let src = "// é\n/// doc\n#[test]\n#[inline]\npub fn a() { \"}\"; }\n\n  fn b(x: i32, _: ()) -> u64 { 1 }";
    let items = pon_front::scan(src).unwrap();
    let text = |i: usize| &src[items[i].start as usize..items[i].end as usize];
    assert_eq!(text(0), "#[test]\n#[inline]\npub fn a() { \"}\"; }");
    assert_eq!((items[0].line, items[0].is_test, items[1].line, items[1].is_test), (5, true, 7, false));
    assert_eq!(text(1), "fn b(x: i32, _: ()) -> u64 { 1 }");
    let pon_front::Sig::Fn(f) = &items[1].sig else { panic!() };
    assert_eq!(f.params, [Type::Prim(Prim::I32), Type::Prim(Prim::Unit)]);
}

#[test]
fn tests_cannot_be_called_from_other_functions() {
    let src = "#[test] fn t() {} #[test] fn u() { t(); } fn f() { t(); }";
    let d = compile(src).err().unwrap();
    assert_eq!((d.len(), d[0].code, d[0].start), (1, "only-for-tests", 51));
    // Nothing else of the tests either, but they can use each other.
    check("#[cfg(test)] fn t() {} fn f() { «t»(); }", &["only-for-tests"], "");
    check("mod a { #[cfg(test)] pub fn t() {} } use a::«t»; fn main() {}", &["only-for-tests"], "");
    check("#[cfg(test)] use std::collections::«HashMap»; fn f(m: HashMap<i32, i32>) {}", &["unsupported"], "");
    if let Err(d) = compile("#[test] fn t() {} #[cfg(test)] fn h() { t(); } #[cfg(test)] mod m { #[test] fn u() { super::h(); } }") { panic!("{d:?}") }
}

#[test]
fn equal_text_gives_equal_ir() {
    let f = "fn f(a: i32) -> i32 { let b = a + 1;\n assert!(b > 0); g(b) }";
    let g = "fn g(a: i32) -> i32 { a }";
    let one = compile(&format!("{f}\n{g}")).ok().unwrap();
    let two = compile(&format!("\n\n\n{f}\n{g}")).ok().unwrap();
    assert_eq!(one.fns, two.fns);
}

/// Brackets are matched before macros are expanded, with the same words.
#[test]
fn brackets_around_macros() {
    for (src, code) in [
        ("macro_rules! a «{» () => { 1 }\nfn main() { a!(); }\n", "unclosed-brace"),
        ("macro_rules! a { () => { 1 } }\nfn main() «{» a!();\n", "unclosed-brace"),
        ("macro_rules! a { () => { 1 } }\nfn main() { a!«(»", "syntax"),
        ("macro_rules! a { () => { 1 } }\nfn main() { a!(«}»\n", "syntax"),
        ("macro_rules! a { () => { 1 } }\nfn main() { a!(); }«}»\n", "unexpected-close-brace"),
        ("mod a «{» //! About a\nfn main() {}\n", "unclosed-brace"),
    ] {
        check(src, &[code], "");
    }
}
