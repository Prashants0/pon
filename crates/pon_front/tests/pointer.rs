mod common;
use common::*;

#[test]
fn pointer_permissions() {
    let dir = temp_dir("raw-permissions");
    for (i, (src, ok)) in [
        ("fn f(p: *const i32) -> i32 { *p }", false),
        ("fn f(p: *mut i32) { *p = 1; }", false),
        ("fn f(p: *const i32) { unsafe { *p = 1; } }", false),
        ("fn f(p: *mut String) -> String { unsafe { *p } }", false),
        ("fn f(p: *const String) -> String { unsafe { *p } }", false),
        ("fn f(x: &i32) { let _ = x as *mut i32; }", false),
        ("fn f(x: &mut i32) { let p = x as *mut _; unsafe { *p += 1; } }", true),
        ("fn f(p: *mut i32) -> *const i32 { p }", true),
        ("fn f(p: *const i32) -> *mut i32 { p }", false),
        ("fn f(p: *mut i32) { unsafe { *p += 1; } *p += 1; }", false),
        ("fn f(p: *const i32) -> i32 { unsafe { *p } }", true),
        ("fn f(p: *mut i32) { unsafe { *p = 1; } }", true),
        ("fn send<T: Send>() {} fn f() { send::<*mut i32>(); }", false),
        ("fn sync<T: Sync>() {} fn f() { sync::<*const i32>(); }", false),
    ].into_iter().enumerate() {
        let src = format!("{src} fn main() {{}}");
        if have_rustc() { assert_eq!(rustc_accepts(&src, &dir, i).is_ok(), ok, "{src}") }
        let result = compile(&src);
        assert_eq!(result.is_ok(), ok, "{src}: {:?}", result.err());
    }
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn unsafe_cell_bounds() {
    for (ty, ok) in [("i32", true), ("std::rc::Rc<i32>", false)] {
        let src = format!("use std::cell::UnsafeCell; fn send<T: Send>() {{}} fn main() {{ send::<UnsafeCell<{ty}>>(); }}");
        assert_eq!(compile(&src).is_ok(), ok, "{src}");
    }
    assert!(compile("use std::cell::UnsafeCell; fn sync<T: Sync>() {} fn main() { sync::<UnsafeCell<i32>>(); }").is_err());
}

#[test]
fn atomic_pointer_bounds_and_orders() {
    let header = "use std::sync::atomic::{AtomicPtr, Ordering::*}; use std::ptr::null_mut;";
    let src = format!("{header} fn both<T: Send + Sync>() {{}} fn main() {{ both::<AtomicPtr<std::rc::Rc<i32>>>(); }}");
    assert!(compile(&src).is_ok());
    for call in ["a.store(null_mut(), Acquire)", "a.load(Release)", "a.compare_exchange(null_mut(), null_mut(), SeqCst, Release)"] {
        let src = format!("{header} fn main() {{ let a = AtomicPtr::<i32>::new(null_mut()); let _ = {call}; }}");
        assert!(compile(&src).err().is_some_and(|d| d.iter().any(|e| e.code == "invalid-atomic-ordering")), "{src}");
    }
}


#[test]
fn pointer_lifetimes() {
    for bad in [
        "fn shrink_mut<'a>(p: *mut &'static str) -> *mut &'a str { p }",
        "fn shrink_cell<'a, 'b>(c: &'b UnsafeCell<&'static str>) -> &'b UnsafeCell<&'a str> { c }",
        "fn shrink_atomic<'a, 'b>(a: &'b AtomicPtr<&'static str>) -> &'b AtomicPtr<&'a str> { a }",
        "fn launder_cast<'a>(r: &'a &'a str) -> *const &'static str { r as *const _ }",
        "fn launder_coerce<'a>(r: &'a str) -> *const &'static str { let p: *const &str = &r; p }",
        "fn launder_deref_const<'a>(p: *const &'a str) -> &'static str { unsafe { *p } }",
        "fn launder_deref_mut<'a>(p: *mut &'a str) -> &'static str { unsafe { *p } }",
    ] {
        let src = format!("use std::cell::UnsafeCell; use std::sync::atomic::AtomicPtr; {bad} fn main() {{}}");
        let errors = compile(&src).err().unwrap_or_else(|| panic!("accepted {bad}"));
        assert!(errors.iter().any(|e| e.code == "wrong-lifetime"), "{bad}: {errors:?}");
    }
}
