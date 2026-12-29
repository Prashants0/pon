mod common;
use common::*;

#[test]
fn invalid_atomic_ordering() {
    let dir = temp_dir("atomic-order");
    for (i, (call, ok)) in [
        ("a.load(Release)", false), ("a.load(AcqRel)", false), ("AtomicU8::load(&a, AcqRel)", true),
        ("a.store(0, Acquire)", false), ("a.store(0, AcqRel)", false),
        ("a.compare_exchange(0, 1, Relaxed, Release)", false),
        ("a.compare_exchange_weak(0, 1, Release, AcqRel)", false),
        ("a.fetch_update(Acquire, Release, Some)", false),
        ("a.update(Relaxed, Release, |n| n)", false), ("a.try_update(Relaxed, AcqRel, Some)", false),
        ("fence(Relaxed)", false), ("compiler_fence(Relaxed)", false),
        ("a.compare_exchange(0, 1, Relaxed, SeqCst)", true),
        ("a.load(ALIAS)", true), ("a.load(local)", true),
    ].into_iter().enumerate() {
        let src = format!("use std::sync::atomic::{{*, Ordering::*}};
            const ALIAS: Ordering = Release;
            fn main() {{ let a = AtomicU8::new(0); let local = Release; let _ = {call}; }}");
        if have_rustc() { assert_eq!(rustc_accepts(&src, &dir, i).is_ok(), ok, "{call}") }
        match compile(&src) {
            Ok(_) => assert!(ok, "{call}"),
            Err(d) => assert!(!ok && d.iter().any(|e| e.code == "invalid-atomic-ordering"), "{call}: {d:?}"),
        }
    }
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn ordering_is_non_exhaustive() {
    let src = "use std::sync::atomic::Ordering::*;
        fn main() { match Acquire { Relaxed | Release | Acquire | AcqRel | SeqCst => () } }";
    assert!(compile(src).err().unwrap().iter().any(|d| d.code == "non-exhaustive"));
}

#[test]
fn shared_static_in_a_record() {
    let src = r#"
        use std::sync::atomic::{*, Ordering::*};
        struct Counter { n: AtomicI8, s: &'static str }
        static X: Counter = Counter { n: AtomicI8::new(-2), s: "hi" };
        static Y: Counter = Counter { n: AtomicI8::new(-2), s: "hi" };
        fn bump() { X.n.fetch_add(1, Relaxed); }
        fn main() {
            bump();
            println!("{} {} {} {}", X.s, X.n.load(Acquire), Y.n.load(Acquire), Y.s);
        }
    "#;
    let p = compile(src).unwrap_or_else(|d| panic!("{d:?}"));
    assert_eq!(run(&p, "main", 100_000).0, "hi -1 -2 hi\n");
}

#[test]
fn no_promoted_interior_mutability() {
    for storage in ["const", "static"] {
        for value in ["&C", "&AtomicU32::new(1)"] {
            let src = format!("use std::sync::atomic::AtomicU32;
                const C: AtomicU32 = AtomicU32::new(1);
                {storage} V: &AtomicU32 = {value}; fn main() {{}}");
            assert!(compile(&src).is_err(), "{src}");
        }
    }
}
