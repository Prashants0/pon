// Wrong accept E0433: `::name` in a `use` means a crate, not what stands beside it. From fuzz, hunt 52472128880.
mod bank {
    pub mod error { pub enum Error { Missing } }
    use ::error::Error;
    pub fn f() -> Error { Error::Missing }
}
fn main() { bank::f(); }
