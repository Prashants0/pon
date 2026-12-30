#[inline(never)]
fn inspect(x: Option<&[()]>) {
    match x { Some(s) => println!("{}", s.len()), None => println!("none") }
}
fn main() {
    let v = vec![(); usize::MAX - 64];
    println!("{}", v.len());
    inspect(Some(&v[..]));
    let z = Some(v);
    println!("{}", z.is_some());
}
