// VALID, BUT REFUSED (low, the same in 814f72ff). rustc prints 4.
// Tovi: error[borrow-conflict]: `y` cannot be used here, because `y` is borrowed by the call, macro or operator around it.
// `y` comes from a function used as a value (`g`) and is given to `g` again; with `m(y)`, or `let y = &mut s;`, it is accepted.
// When `g(y)` is looked at, nobody knows yet that `y` is a `&mut`, so it is moved and not borrowed again.
fn m<T: ?Sized>(t: &mut T) -> &mut T { t }
fn main() { let mut s = vec![1, 2, 3]; let g = m; let y = g(&mut s); g(y).push(6); println!("{}", y.len()); }
