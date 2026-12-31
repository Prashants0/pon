// rustc --edition=2024 (debug and -O): exits 0, prints `else_ok:Some("set")\nlet_else_rc=1\n`.
// Tovi (debug and --release): panics (exit 101, "RefCell already mutably borrowed") in `test_refcell`,
// and prints `let_else_rc=2` in `test_rc` because scrutinee temporaries are not dropped before entering `else`.
// Place: crates/tovi_front/src/lower/choose.rs:533 (`unpack` runs `l.expr(n.c, To::Nowhere)` before unwinding `temps..`).
use std::cell::RefCell;
use std::rc::Rc;
fn test_refcell() {
    let c: RefCell<Option<String>> = RefCell::new(None);
    let Some(s) = c.borrow().as_ref().cloned() else {
        *c.borrow_mut() = Some(String::from("set"));
        println!("else_ok:{:?}", *c.borrow());
        return;
    };
    println!("got {s}");
}
fn test_rc() {
    let r = Rc::new(1);
    let None = Some(r.clone()) else {
        println!("let_else_rc={}", Rc::strong_count(&r));
        return;
    };
}
fn main() {
    test_refcell();
    test_rc();
}
