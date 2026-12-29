// A guard can move an option after testing its tag when nothing needs it later.
fn main() {
    let x = Some(String::from("hi"));
    match x {
        Some(_) if { drop(x); false } => (),
        _ => (),
    }
}
