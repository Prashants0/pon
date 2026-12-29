// Wrong accept E0491 (a `Fn` bound names `&'a &'b str`, and nothing says that 'b lasts as long as 'a), from hunt 52463606905 changed 2. For the lifetimes part.
fn go<'a, 'b, F: Fn(&'a &'b str) -> usize>(f: F, c: &'a str) -> &'a str { c }
fn main() {}
