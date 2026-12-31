// rustc --edition=2024 (debug and -O): exits 0, prints `let_wild=2\nstmt=1\ng=5\n`.
// Tovi (debug and --release): prints `let_wild=2\nstmt=2\n` then panics (exit 101, "RefCell already mutably borrowed").
// Same bug occurs for discarded `s.0;`, `*b;`, `{ outer };`, `loop { break outer; };`, and `b;` (`Box<dyn T>`).
// Place: crates/tovi_front/src/lower.rs:754-759 (`K::Path | K::Field | K::Index | K::Deref` returns `NO_VALUE` on `To::Nowhere` without moving/dropping)
// and lower.rs:1845 (`let _ = x;` and `x;` are lowered identically, though only `x;` moves and drops in Rust).
use std::cell::RefCell;
use std::rc::Rc;
fn main() {
    let r = Rc::new(1);
    let a = r.clone();
    let _ = a;
    println!("let_wild={}", Rc::strong_count(&r));
    a;
    println!("stmt={}", Rc::strong_count(&r));

    let c = RefCell::new(5);
    let g = c.borrow_mut();
    g;
    println!("g={}", *c.borrow());
}
