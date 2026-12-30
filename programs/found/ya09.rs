// A bool lies on a word of the String that another variant has, and is written behind a `&mut`: the store of the byte is the last one.
#[inline(never)]
fn set(p: &mut Result<String, bool>, x: Result<String, bool>) { *p = x }
#[inline(never)]
fn swap(p: &mut Result<&'static str, bool>, x: Result<&'static str, bool>) -> Result<&'static str, bool> { std::mem::replace(p, x) }
fn main() {
    // Through lists, so that they are not made parts of `main`.
    type Text = Result<String, bool>; type Word = Result<&'static str, bool>;
    let sets: [fn(&mut Text, Text); 2] = [set, |_, _| {}];
    let swaps: [fn(&mut Word, Word) -> Word; 2] = [swap, |_, x| x];
    let mut a = [Ok("a".to_string()), Err(false)];
    for (i, r) in a.iter_mut().enumerate() { sets[i / 2](r, Err(true)); println!("{r:?}"); }
    let mut b = [Ok("b"), Err(false)];
    for (i, r) in b.iter_mut().enumerate() { let old = swaps[i / 2](r, Err(true)); println!("{old:?} {r:?}"); }
}
