// rustc --edition=2024 (debug and -O): exits 0, prints `35`.
// Tovi debug and --release: crashes with SIGSEGV (signal 11 / exit 139) or prints wrong result `2` (reads uninitialized stack),
// and crashes with SIGSEGV (signal 11) under Guard Malloc (`DYLD_INSERT_LIBRARIES=/usr/lib/libgmalloc.dylib`).
// Passing the same `Box<dyn Fn(i32) -> Box<dyn Handler>>` to `fn id<T>(x: T) -> T` panics the compiler (ICE at types.rs:78:31).
// Place: crates/tovi_front/src/traits.rs:106 (`Types::write` serializes `Type::Dyn` with lifetime `0` (`ANON`) instead of `STATIC`;
// when `Types::known` re-resolves `dyn Fn(i32) -> Box<dyn Handler>` during monomorphization, `filled` rejects `ANON`,
// `known` returns `ERR`, and `Lower::header` at lower.rs:1791 falls back to `UNIT`, emitting a 0-arg call to `Iterator::map`).
trait Handler { fn handle(&self, x: i32) -> i32; }
struct Add(i32);
struct Mul(i32);
impl Handler for Add { fn handle(&self, x: i32) -> i32 { x + self.0 } }
impl Handler for Mul { fn handle(&self, x: i32) -> i32 { x * self.0 } }
fn main() {
    let factories: Vec<Box<dyn Fn(i32) -> Box<dyn Handler>>> = vec![
        Box::new(|k| Box::new(Add(k))),
        Box::new(|k| Box::new(Mul(k))),
    ];
    let handlers: Vec<Box<dyn Handler>> = factories.iter().map(|f| f(5)).collect();
    let mut acc = 2;
    for h in &handlers { acc = h.handle(acc); }
    println!("{acc}");
}
