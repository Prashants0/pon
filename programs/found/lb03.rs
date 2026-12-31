// rustc: accepted (prints 2). Tovi refuses (`unknown-variable` without modules; `unsupported` with modules):
// `Scope::number` (`written.rs:456`) uses `text.split_inclusive("Self")` and checks only the character before `Self`,
// not the character after `Self`, so `Selfish` inside an `impl S` array length is rewritten to `Sish` / `crate::m::Sish`.
mod m {
    pub const Selfish: usize = 2;
    pub struct S;
    impl S {
        pub fn f() -> [i32; Selfish] { [1, 2] }
    }
}
fn main() { println!("{}", m::S::f().len()) }
