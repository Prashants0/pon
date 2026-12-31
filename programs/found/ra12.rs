// Wrong accept, rustc E0597: `let _ = place`, `_ = place` and `match place { _ => .. }` name a place without reading
// it. For rustc that is still a use of what is borrowed in it (loans in `r` must be alive), but no access: a moved or
// mutably borrowed place may be named so. Tovi counts it as nothing at all.
// Also: `let mut v = vec![1]; let r = &v[0]; v.push(1); let _ = r;` (E0502), `let _ = *r;`, `let _ = t.1;` with a
// borrow in t.0, `match t { _ => {} }`, `_ = r;`.
// Must stay accepted: `drop(q); let _ = q.b;`, `let p = &mut *r; let _ = r; p.push(1);`, `let p = &mut q; let _ = q.b; p.b = 1;`
fn main() { let r; { let s = String::from("a"); r = &s; } let _ = r; }
