// Wrong accept E0597, Fn argument lifetime forces a local borrow to be static. Changed hunt 52467170238.
fn same<'l, 'a>(c: &'a &'l str) -> &'a &'l str { c }
fn go<'a, 'b, F: Fn(&'a &'static str) -> &'a &'b str>(f: F, c: &'b &'static str) -> &'a &'b str { c }
fn main() { let thing: &str = "ok"; let r = go(same, &thing); }
