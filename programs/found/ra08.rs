// MEDIUM (wrong accept): Well-formedness of written fn-pointer and dyn-Fn types in bodies is skipped
// because annotate(Type::Pointer) and object_run(of.is_call()) force `sound: false`.
// rustc --edition 2024 refuses (lifetime may not live long enough). tovi36 accepts.
fn f<'a, 'b>() {
    let _: Option<fn(&'a &'b str)> = None;
    let _: Option<Box<dyn Fn(&'a &'b str)>> = None;
}
fn main() {}
