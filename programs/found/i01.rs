// rustc --edition=2024 (debug and -O): refuses with E0597 (`local` does not live long enough; RefCell is invariant).
// Tovi (debug and --release): accepts, stores a dangling `&str` into `RefCell<&'static str>`, reads freed memory,
// and crashes with SIGSEGV (signal 11) under Guard Malloc (`DYLD_INSERT_LIBRARIES=/usr/lib/libgmalloc.dylib`).
// Same UAF occurs for `Box<dyn Fn(&'a RefCell<&'static str>) -> &'a RefCell<&'b str>>`, `fn(&'a RefCell<&'static str>) -> &'a RefCell<&'b str>`,
// `&'a mut &'static str`, and `&'a mut (dyn Sink<&'static str> + 'static)`.
// Place: crates/tovi_front/src/flow/generic.rs:554-557 (`agrees` checks `has.ret` covariantly without `fixed_in(has.types.1)`).
use std::cell::RefCell;
fn expose<'a, 'b, F: Fn(&'a RefCell<&'static str>) -> &'a RefCell<&'b str>>(
    f: F,
    c: &'a RefCell<&'static str>,
) -> &'a RefCell<&'b str> {
    f(c)
}
fn main() {
    let cell: RefCell<&'static str> = RefCell::new("ok");
    {
        let local = String::from("dangling");
        let aliased = expose(|c: &RefCell<&'static str>| c, &cell);
        *aliased.borrow_mut() = &local;
    }
    println!("{}", *cell.borrow());
}
