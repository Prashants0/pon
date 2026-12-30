//! Structural obligations, including the fields discovered during capture analysis.
mod common;
use common::*;

#[test]
fn transfers_and_sharing() {
    let cases = [
        (false, "fn a(n: i32) -> impl Sized { if n == 0 { return 1; } send(a(n - 1)); 1 }"),
        (true, "fn a(n: i32) -> impl Send { if n == 0 { return 1; } send(a(n - 1)); 1 }"),
        (true, "fn a(n: i32) -> impl Sized { if n == 0 { return 1; } a(n - 1) }"),
        (true, "fn a(n: i32) -> impl Sized { if n == 0 { 1 } else { a(n - 1) } }"),
        (true, "fn a(n: i32) -> impl Sized { if n != 0 { return a(n - 1); } 1 }"),
        (true, "trait A {} trait N {} impl<T: Send + ?Sized> N for T {} impl N for dyn A {}"),
        (false, "trait A: Send {} trait N {} impl<T: Send + ?Sized> N for T {} impl N for dyn A {}"),
        (true, "trait A {} type D = dyn A + Send; fn f(x: Box<D>) { send(x) }"),
        (false, "trait A {} type D = dyn A + Send; fn f(x: D) {}"),
        (true, "trait H { type O; } fn f<T: H<O: Send + Sync>>(x: T::O) { send(x) }"),
        (false, "trait H { type O; } struct Q; impl H for Q { type O = Rc<i32>; } fn f<T: H<O: Send>>() {} fn g() { f::<Q>(); }"),
        (true, "trait A {} fn f(x: Box<dyn A + Send>, y: Box<dyn A>, c: bool) { let _z = if c { x } else { y }; }"),
        (false, "trait A {} fn f(x: Box<dyn A + Send>, y: Box<dyn A>, c: bool) { let z = if c { x } else { y }; send(z); }"),
        (true, "fn f() { send(panic!()) }"),
        (false, "fn f() { send(std::env::args()); }"),
        (false, "fn f() { sync(std::env::args().skip(1)); }"),
        (false, "fn f(x: std::fmt::Arguments<'_>) { send(x); }"),
        (false, "fn f(x: &mut std::fmt::Formatter<'_>) { sync(x); }"),
        (false, "fn f(x: &mut std::fmt::Formatter<'_>) { send(x.debug_list()); }"),
        (false, "fn f(x: &mut std::fmt::Formatter<'_>) { sync(x.debug_map()); }"),
        (false, "fn f(x: &mut std::fmt::Formatter<'_>) { send(x.debug_tuple(\"X\")); }"),
        (false, "fn f(x: &mut std::fmt::Formatter<'_>) { sync(x.debug_struct(\"X\")); }"),
        (false, "fn f(x: &mut std::fmt::Formatter<'_>) { send(x.debug_set()); }"),
        (true, "fn f() { send(std::iter::empty::<Rc<i32>>()); }"),
        (true, "fn f() { sync(std::io::stdin().lock()); }"),
        (false, "fn f() { send(std::io::stdin().lock()); }"),
        (false, "fn f() { sync(std::io::stdout().lock()); }"),
        (false, "fn f() { sync(std::io::stderr().lock()); }"),
        (true, "fn f() { send(std::sync::atomic::AtomicI32::new(1)); }"),
        (true, "fn f() { sync(std::collections::HashMap::<u32, String>::new()); }"),
        (true, "fn f(x: std::collections::HashMap<u8, std::collections::HashSet<u8>>) { send(move || x.len()); }"),
        (true, "fn f(x: std::collections::HashMap<u8, Cell<u8>>) { send(x); }"),
        (false, "fn f(x: std::collections::HashMap<u8, Cell<u8>>) { sync(x); }"),
        (false, "fn f(x: std::collections::HashSet<Rc<u8>>) { send(x); }"),
        (true, "use std::hash::*; type D = BuildHasherDefault<DefaultHasher>; fn f(x: std::collections::HashMap<u8, u8, D>, y: std::collections::HashSet<u8, D>) { send(x); sync(y); }"),
        (true, "fn f(x: std::hash::RandomState) { sync(x); }"),
        (true, "struct S(Cell<u8>); fn f(x: std::collections::HashMap<u8, u8, S>) { send(x); }"),
        (false, "struct S(Cell<u8>); fn f(x: std::collections::HashMap<u8, u8, S>) { sync(x); }"),
        (false, "struct S(Rc<u8>); fn f(x: std::collections::HashSet<u8, S>) { send(x); }"),
        (true, "fn f(x: std::collections::hash_map::Iter<'_, u8, u8>, y: std::path::Component<'_>) { send(x); sync(y); }"),
        (false, "fn f(x: std::collections::hash_map::Iter<'_, u8, Cell<u8>>) { send(x); }"),
        (true, "fn f(x: Box<dyn Send + Sync>) { let a: Box<dyn Sync> = x; }"),
        (false, "fn f(x: Box<dyn Sync>) { let a: Box<dyn Send> = x; }"),
        (false, "struct S(Rc<u8>); trait A: Send {} impl A for S {}"),
        (false, "struct S; trait A {} impl<T: Send> A for T {} impl A for S {}"),
        (true, "fn f<T: Send + Sync>(x:T) { send(move || drop(x)); }"),
        (false, "fn f<T: Send>(x:T) { send(|| &x); }"),
        (false, "fn f(x: &std::cell::RefCell<i32>) { send(x); }"),
        (true, "fn f(x: &mut std::cell::RefCell<i32>) { send(x); }"),
        (true, "use std::marker::Send as Share; trait A {} fn f(x: Box<dyn A + Share>) { send(x); }"),
        (false, "trait A {} trait Sync {} fn f(x: Box<dyn A + Sync>) {}"),
        (false, "trait A {} fn f(x: Box<dyn A + other::Send>) {}"),
        (true, "fn f(x: Box<dyn Send + Sync>) { send(x); }"),
        (false, "fn f(x: Rc<i32>) { let g = move || *x; send(move || g()); }"),
        (false, "fn f(x: Rc<i32>) { let a: Box<dyn Send> = Box::new(x); }"),
        (true, "fn f(x: Box<dyn Sync + Send>) { let y: Box<dyn Send + Sync> = x; }"),
        (true, "fn f(x: i32) { let a: Box<dyn Fn() -> i32 + Send> = Box::new(move || x); println!(\"{}\", a()); }"),
        (true, "fn f<T: Send>(x: T) { send(Some(vec![x])); }"),
        (false, "fn f<T>(x: T) { send(Some(vec![x])); }"),
        (true, "fn f<T: Sync>(x: &T) { send(x); }"),
        (false, "fn f<T: Send>(x: &T) { send(x); }"),
        (true, "fn f<T: Send>(x: &mut T) { send(x); }"),
        (false, "fn f<T: Send>(x: &mut T) { sync(x); }"),
        (true, "fn f(x: RefCell<String>) { send(x); }"),
        (false, "fn f(x: RefCell<String>) { sync(x); }"),
        (false, "fn f(x: Cell<Rc<u8>>) { send(x); }"),
        (false, "fn f(x: std::rc::Weak<i32>) { sync(x); }"),
        (false, "fn f(x: std::cell::Ref<'_, i32>) { send(x); }"),
        (false, "fn f(x: std::marker::PhantomData<Rc<i32>>) { send(x); }"),
        (false, "enum E { A, B(Rc<u8>) } fn f() { send(E::A); }"),
        (true, "struct Tree<T>(T, Vec<Tree<T>>); fn f(x: Tree<i32>) { send(x); }"),
        (false, "struct Tree<T>(T, Vec<Tree<T>>); fn f(x: Tree<Rc<u8>>) { send(x); }"),
        (true, "fn f(x: fn(Rc<i32>) -> Rc<i32>) { send(x); }"),
        (false, "struct X; impl Send for X {}"),
        (true, "struct X; trait Send {} impl Send for X {}"),
        (true, "fn f(x: Cell<i32>) { send(move || x.get()); }"),
        (false, "fn f(x: Cell<i32>) { send(|| x.get()); }"),
        (false, "fn f(x: Rc<i32>) { send(move || *x); }"),
        (false, "fn f(x: Rc<i32>) { send(Some(move || *x)); }"),
        (true, "fn f(x: (Rc<i32>, String)) { send(move || x.1.len()); }"),
        (false, "fn f(x: Cell<i32>) { sync(move || x.get()); }"),
        (true, "fn f(x: Box<dyn Fn() + Send>) { send(x); }"),
        (false, "fn f(x: Box<dyn Fn()>) { send(x); }"),
        (false, "fn f(x: Rc<i32>) { let a: Box<dyn Fn() -> i32 + Send> = Box::new(move || *x); }"),
        (true, "fn f(x: i32) { let a: Box<dyn Fn() -> i32 + Send> = Box::new(move || x); send(a); }"),
        (true, "trait A: Send {} fn f(x: Box<dyn A>) { send(x); }"),
        (false, "trait A {} fn f(x: Box<dyn A>) { let y: Box<dyn A + Sync> = x; }"),
        (true, "trait A {} fn f(x: Box<dyn A + Send + Sync>) { let y: Box<dyn A + Sync> = x; }"),
        (false, "trait A {} impl A for Cell<u8> {} fn f(x: &Cell<u8>) { let a: &(dyn A + Sync) = x; }"),
        (true, "fn f(x: Box<dyn Send>) { send(x); }"),
        (false, "fn f(x: Box<dyn Send>) { sync(x); }"),
        (false, "fn f(x: Box<dyn Fn(i32)>) { let a: Box<dyn Fn(i32) + Send> = x; }"),
        (true, "fn f<T: std::marker::Send>(x: T) { send(x); }"),
    ];
    let srcs: Vec<_> = cases.iter().map(|(_, body)| format!("use std::rc::Rc; use std::cell::{{Cell, RefCell}}; fn send<T: Send>(_: T) {{}} fn sync<T: Sync>(_: T) {{}} {body} fn main() {{}}")).collect();
    let rust = have_rustc().then(|| rustc_rejects(&srcs, &temp_dir("auto_traits")));
    let mut wrong = vec![];
    for (i, (expected, body)) in cases.iter().enumerate() {
        if let Some(r) = &rust { assert_eq!(r[i].is_none(), *expected, "{body} {:?}", r[i]); }
        let result = compile(&srcs[i]);
        if result.is_ok() != *expected {
            wrong.push(format!("{body} {:?}", result.err().map(|d| d[0].message.clone())));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn through_a_generic_and_an_object() {
    let src = r#"
        fn call<T: Send + Fn() -> i32>(f: T) -> i32 { f() }
        fn main() {
            let n = 41;
            let f: Box<dyn Fn() -> i32 + Send> = Box::new(move || n + 1);
            println!("{}", call(f));
        }
    "#;
    let p = compile(src).unwrap_or_else(|d| panic!("{d:?}"));
    assert_eq!(run(&p, "main", 100_000).0, "42\n");
}

#[test]
fn thread_safe_boxed_errors() {
    let src = r#"
        use std::error::Error;
        type Fault = Box<dyn Error + Send + Sync>;
        fn small(s: &str) -> Result<u8, Fault> {
            if s.is_empty() { return Err("empty".into()); }
            let n: i32 = s.parse()?;
            if n > 255 { Err(format!("too big: {n}"))?; }
            Ok(n as u8)
        }
        fn main() {
            for s in ["x", "", "300"] { println!("{}", small(s).unwrap_err()); }
        }
    "#;
    let p = compile(src).unwrap_or_else(|d| panic!("{d:?}"));
    assert_eq!(run(&p, "main", 100_000).0, "invalid digit found in string\nempty\ntoo big: 300\n");
    for bound in ["Send", "Sync"] { assert!(compile(&src.replace("Send + Sync", bound)).is_err()) }
}

#[test]
fn auto_traits_of_opaque_results() {
    let src = r#"
        fn send<T: Send>(x: T) -> T { x }
        fn one() -> impl Fn() -> i32 { || 1 }
        fn two(n: i32) -> impl Fn() -> i32 { move || n }
        fn three() -> impl Iterator<Item = i32> { (0..3).map(|x| x + 1) }
        fn main() {
            println!("{}", send(one())());
            println!("{}", send(two(2))());
            let i = three();
            println!("{}", send(move || i.last().unwrap())());
        }
    "#;
    let p = compile(src).unwrap_or_else(|d| panic!("{d:?}"));
    assert_eq!(run(&p, "main", 100_000).0, "1\n2\n3\n");
    assert!(compile(&src.replace("|| 1", "let x = std::rc::Rc::new(1); move || *x")).is_err());
}
