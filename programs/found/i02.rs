// rustc --edition=2024 (debug and -O): refuses with E0597 (`s` does not live long enough).
// Tovi (debug and --release): accepts, reads freed String memory (prints garbage bytes),
// and crashes with SIGSEGV (signal 11) under Guard Malloc (`DYLD_INSERT_LIBRARIES=/usr/lib/libgmalloc.dylib`).
// Same UAF occurs for `impl Sink<&'a str>` (storing dangling `&str` into `&'static str`) and `impl Sub<&'a str>`.
// Place: crates/tovi_front/src/flow/generic.rs:219-223 (`by_bound` for `is_hidden` only flows into trait lifetime params, ignoring trait type-param lifetimes `runs[1..is.args.len()]`).
trait Give<X> { fn get(&self) -> X; }
struct Hold<'a>(&'a str);
impl<'a> Give<&'a str> for Hold<'a> { fn get(&self) -> &'a str { self.0 } }
fn make<'a>(s: &'a str) -> impl Give<&'a str> { Hold(s) }
fn main() {
    let out: &str;
    {
        let s = String::from("dangling_impl");
        let g = make(&s);
        out = g.get();
    }
    println!("{out}");
}
