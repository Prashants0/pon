// MEDIUM (needless refusal): `macros/inner.rs` renames struct pattern field inside `if let Some(s { x })` when `s` is lowercase and a macro-local `const x` is renamed; rustc accepts and prints "0 0", tovi refuses with `error[unknown-field]: in m!: s has no field x`. crates/tovi_front/src/macros/inner.rs:99-113
#[allow(non_camel_case_types)]
struct s {
    x: i32,
}
macro_rules! m {
    ($v:expr) => {{
        const x: i32 = 1;
        let _ = x;
        if let Some(s { x }) = $v {
            x
        } else {
            0
        }
    }};
}
fn main() {
    println!("{} {}", m!(Some(s { x: 10 })), m!(Some(s { x: 20 })));
}
