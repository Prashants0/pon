//! Compare both native generators with rustc. A weak CAS is only required to
//! fail on a mismatch. Its success path is tested by the retrying updates.
use std::{fs, process::Command};

fn compare(name: &str, src: &str, panics: usize) {
    let dir = std::env::temp_dir().join(format!("pon-atomic-{name}-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("main.rs"), src).unwrap();
    let mut expected = vec![];
    let modes: &[&str] = &["rustc", "debug", "release"];
    for &mode in modes {
        let mut cmd = if mode == "rustc" {
            let mut c = Command::new("rustc");
            c.args(["--edition=2024", "-Awarnings", "-O"]);
            c
        } else {
            let mut c = Command::new(env!("CARGO_BIN_EXE_pon"));
            c.args(["build", "--no-daemon"]);
            if mode == "release" { c.arg("--release"); }
            c
        };
        let build = cmd.current_dir(&dir).args(["main.rs", "-o", mode]).output().unwrap();
        assert!(build.status.success(), "{mode}: {}", String::from_utf8_lossy(&build.stderr));
        for i in 0..panics.max(1) {
            let out = Command::new(dir.join(mode)).arg(i.to_string()).output().unwrap();
            let err = String::from_utf8_lossy(&out.stderr);
            assert_eq!(out.status.success(), panics == 0, "{mode} {i}: {err}");
            if panics > 0 { assert_eq!(out.status.code(), Some(101), "{mode} {i}"); }
            let result = if panics == 0 { String::from_utf8(out.stdout).unwrap() }
                else { err.lines().find(|s| s.starts_with("there is no such thing")).unwrap_or_else(|| panic!("{err}")).to_owned() };
            if mode == "rustc" { expected.push(result) } else { assert_eq!(result, expected[i], "{mode} {i}") }
        }
    }
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn widths() {
    let mut src = String::from("use std::sync::atomic::{*, Ordering::*};\n");
    let mut main = String::from("fn main() {\n");
    for sign in ["I", "U"] {
        for size in ["8", "16", "32", "64", "size"] {
            let ty = format!("{sign}{size}");
            src.push_str(&r#"
fn testTYPE() {
    let v = [AtomicTYPE::new(17), AtomicTYPE::new(-3i64 as NUM), AtomicTYPE::new(42)];
    let x = &v[1];
    println!("{} {}", x.fetch_min(2, Relaxed), x.load(Acquire));
    x.store(2, Relaxed);
    println!("{} {}", x.fetch_max(-3i64 as NUM, Release), x.load(SeqCst));
    x.store(NUM::MAX, Release);
    println!("{} {}", x.fetch_add(1, SeqCst), x.fetch_sub(1, Acquire));
    println!("{} {}", x.fetch_and(13, AcqRel), x.fetch_or(16, Relaxed));
    println!("{} {}", x.fetch_xor(3, Release), x.fetch_nand(10, SeqCst));
    println!("{}", x.swap(-1i64 as NUM, Acquire));
    println!("{:?}", x.compare_exchange(-1i64 as NUM, 5, Release, Relaxed));
    println!("{:?}", x.compare_exchange(5, 7, Relaxed, Acquire));
    println!("{:?}", x.compare_exchange_weak(5, 9, AcqRel, Relaxed));
    println!("{} {} {}", v[0].load(Relaxed), x.load(Relaxed), v[2].load(Relaxed));
}
"#.replace("TYPE", &ty).replace("NUM", &ty.to_lowercase()));
            main.push_str(&format!("test{ty}();\n"));
        }
    }
    compare("widths", &(src + &main + "}"), 0);
}

#[test]
fn statics_and_updates() {
    compare("statics", r#"
use std::sync::atomic::{*, Ordering::*};
static A: AtomicUsize = AtomicUsize::new(12);
static B: AtomicUsize = AtomicUsize::new(12);
fn inc() { A.fetch_add(3, Release); }
fn read() -> usize { A.load(Acquire) }
fn main() {
    println!("{} {}", Acquire as u8, Release as u8);
    inc();
    fence(Acquire);
    compiler_fence(Release);
    println!("{} {} {:?}", read(), B.load(Relaxed), A);
    println!("{:?}", A.try_update(AcqRel, Acquire, |v| Some(v + 1)));
    println!("{}", A.update(SeqCst, SeqCst, |v| v + 1));
    println!("{:?}", A.fetch_update(Relaxed, Relaxed, |_| None));
    let mut b = AtomicBool::default();
    *b.get_mut() = true;
    println!("{} {}", b.fetch_nand(true, Relaxed), b.fetch_nand(false, Release));
    println!("{} {}", b.fetch_not(SeqCst), b.into_inner());
}
"#, 0);
}

#[test]
fn dynamic_order_checks() {
    compare("panics", r#"
use std::sync::atomic::*;
fn main() {
    let v = AtomicU8::new(1);
    let n = std::env::args().nth(1).unwrap().parse::<usize>().unwrap();
    let o = [Ordering::Release, Ordering::AcqRel, Ordering::Acquire, Ordering::AcqRel,
             Ordering::Release, Ordering::AcqRel, Ordering::Relaxed, Ordering::Relaxed, Ordering::Release][n];
    match n {
        0 | 1 => { v.load(o); },
        2 | 3 => v.store(2, o),
        4 | 5 => { let _ = v.compare_exchange(1, 2, Ordering::SeqCst, o); },
        6 => fence(o),
        7 => compiler_fence(o),
        _ => { AtomicU8::load(&v, Ordering::Release); },
    }
}
"#, 9);
}

#[test]
fn constants_and_static_aliases() {
    compare("alias", r#"
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
const C: AtomicU32 = AtomicU32::new(5);
static A: AtomicU32 = AtomicU32::new(5);
static B: &AtomicU32 = &A;
static P: (&AtomicU32, &AtomicU32) = (&A, &A);
fn inc() { B.fetch_add(2, Relaxed); }
fn main() {
    println!("{} {}", C.fetch_add(1, Relaxed), C.load(Relaxed));
    let r = &C;
    r.store(9, Relaxed);
    println!("{} {}", r.load(Relaxed), C.load(Relaxed));
    inc();
    println!("{} {}", A.load(Relaxed), B.load(Relaxed));
    P.0.fetch_add(1, Relaxed);
    println!("{} {} {}", A.load(Relaxed), P.0.load(Relaxed), P.1.load(Relaxed));
}
"#, 0);
}

#[test]
fn raw_pointers() {
    compare("pointers", r#"
use std::ptr::{null, null_mut};
fn add(p:*mut i32){unsafe { *p += 1; }}
fn main(){
    let mut x=41i32;
    let p=&mut x as *mut _;
    let q=p as *const i32;
    add(p);
    println!("{} {} {} {} {}",unsafe{*q},x,p.is_null(),q==p.cast_const(),p.addr()==p as usize);
    add(&mut x);
    let r: *const i32 = &x;
    println!("{}", unsafe { *r });
    let z:*mut i32=null_mut();
    println!("{} {}",z.is_null(),null::<i32>().is_null());
}
"#, 0);
}

#[test]
fn unsafe_cells() {
    compare("unsafe-cell", r#"
use std::cell::UnsafeCell;
fn inc(a: &UnsafeCell<i32>, b: &UnsafeCell<i32>) -> i32 {
    unsafe { *a.get() += 2; *b.get() }
}
fn main() {
    let mut n = UnsafeCell::new(5);
    println!("{}", inc(&n, &n));
    println!("{}", UnsafeCell::raw_get(&n) == n.get());
    *n.get_mut() += 1;
    println!("{}", n.into_inner());
    let text = UnsafeCell::new(String::from("hello"));
    unsafe { (*text.get()).push_str("!"); }
    println!("{}", text.into_inner());
}
"#, 0);
}

#[test]
fn atomic_pointers() {
    compare("atomic-ptr", r#"
use std::sync::atomic::{AtomicPtr, Ordering::*};
use std::ptr::null_mut;
static A: AtomicPtr<i32> = AtomicPtr::new(null_mut());
fn main() {
    let mut n = 42i32;
    let p: *mut i32 = &mut n;
    println!("{}", A.load(Relaxed).is_null());
    A.store(p, Release);
    println!("{}", unsafe { *A.load(Acquire) });
    println!("{}", A.compare_exchange(null_mut(), p, SeqCst, Acquire) == Err(p));
    println!("{}", A.compare_exchange(p, null_mut(), SeqCst, Relaxed) == Ok(p));
    println!("{}", A.swap(p, AcqRel).is_null());
    println!("{}", A.fetch_ptr_add(2, Relaxed) == p);
    println!("{}", A.fetch_ptr_sub(2, Relaxed).addr() - p.addr());
    println!("{}", A.fetch_byte_add(1, Relaxed) == p);
    println!("{}", A.fetch_byte_sub(1, Relaxed).addr() - p.addr());
    A.fetch_or(1, Relaxed);
    A.fetch_xor(1, Relaxed);
    println!("{}", A.fetch_and(usize::MAX, Relaxed) == p);
    println!("{}", A.fetch_update(SeqCst, Relaxed, |_| Some(null_mut())) == Ok(p));
    let mut b = AtomicPtr::new(p);
    println!("{}", unsafe { *b.as_ptr() } == p);
    *b.get_mut() = null_mut();
    println!("{}", b.into_inner().is_null());
}
"#, 0);
}

#[test]
fn pointer_words() {
    compare("pointer-words", r#"
fn pun_load(p: *mut u64, q: *mut usize) -> (u64, u64) {
    let a = unsafe { *p };
    unsafe { *q = 0x123456789abcdef0; }
    let b = unsafe { *p };
    (a, b)
}
fn pun_loop(p: *mut u64, q: *mut usize, n: usize) -> u64 {
    let mut sum = 0u64;
    for i in 0..n {
        unsafe { *q = i + 1; }
        sum += unsafe { *p };
    }
    sum
}
fn main() {
    let mut x: u64 = 1;
    let p: *mut u64 = &mut x;
    let q: *mut usize = p.cast();
    let (a, b) = pun_load(p, q);
    println!("{a} {b:x} {x:x}");
    let mut y: u64 = 0;
    let py: *mut u64 = &mut y;
    let qy: *mut usize = py.cast();
    println!("{} {}", pun_loop(py, qy, 5), y);
}
"#, 0);
}

#[test]
fn pointer_address() {
    compare("pointer-address", r#"
fn read_ptr(p: *const i32) -> i32 { unsafe { *p } }
fn bump_ptr(p: *mut i32) { unsafe { *p += 1; } }
struct S;
impl S { fn take(&self, p: *const i32) -> i32 { unsafe { *p } } }

fn main() {
    let x = 5;
    let mut y = 10;
    bump_ptr(&mut y);
    println!("{} {} {}", read_ptr(&x), y, S.take(&x));
}
"#, 0);
}

#[test]
fn pointer_reborrow() {
    compare("pointer-reborrow", r#"
fn f(x: &mut i32) -> (i32, i32, i32) {
    let p: *mut i32 = x;
    let q: *const i32 = x;
    let a = *x;
    unsafe { *p = 50; }
    let b = *x;
    *x = 70;
    let c = unsafe { *q };
    (a, b, c)
}
fn main() {
    let mut n = 10;
    let (a, b, c) = f(&mut n);
    println!("{a} {b} {c} {n}");
}
"#, 0);
}

#[test]
fn pointer_boundaries() {
    compare("pointer-boundaries", r#"
use std::cell::Cell;
use std::sync::atomic::{AtomicU64,AtomicUsize,Ordering::*};
fn assign(p: *mut usize, a: usize) { unsafe { *p = a; } }
fn read<T:Copy>(p: *const T) -> T { unsafe { *p } }
fn through_call(p: *mut u64, q:*mut usize, set: fn(*mut usize,usize)) {
    let a = read(p);
    set(q, 29);
    let b = read(p);
    println!("{} {}", a,b);
}
fn through_cells(a:&Cell<u64>, b:&Cell<usize>) {
    let first = a.get();
    b.set(51);
    println!("{} {}",first, a.get());
}
fn through_atomics(a:&AtomicU64,b:&AtomicUsize) {
    let first=a.load(Relaxed);
    b.store(71,Relaxed);
    println!("{} {}",first,a.load(Relaxed));
}
fn main() {
    let mut x=1u64;
    let p:*mut u64=&mut x;
    let q:*mut usize=p.cast();
    let get=|| unsafe { *p };
    let a=get();
    assign(q,13);
    println!("{} {}",a,get());
    through_call(p,q,assign);
    unsafe { through_cells(&*p.cast::<Cell<u64>>(), &*q.cast::<Cell<usize>>()); }
    unsafe { through_atomics(&*p.cast::<AtomicU64>(), &*q.cast::<AtomicUsize>()); }
}
"#, 0);
}
