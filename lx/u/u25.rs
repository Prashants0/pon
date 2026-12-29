use std::convert::Infallible;
fn main() { let mut r: Result<String, Infallible> = Ok("a".into()); let Ok(s) = &mut r else { return }; s.push('b'); while let Ok(ref x) = r { println!("{x}"); break; } let Ok(ref y) = r; println!("{y}"); }
