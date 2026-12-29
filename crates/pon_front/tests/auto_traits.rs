//! Structural obligations, including the fields discovered during capture analysis.
mod common;
use common::*;

#[test]
fn transfers_and_sharing() {
    let cases = [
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
