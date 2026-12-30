// A guard of an or-pattern can run twice and cannot move the same value twice.
fn main() {
    let y = Some(String::from("hi"));
    match 1 {
        1 | 2 if match y { Some(z) => { drop(z); false }, _ => false } => (),
        _ => (),
    }
}
