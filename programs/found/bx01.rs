// A guard cannot assign a place tested by another arm.
fn main() {
    let mut x = 1;
    match x {
        0 => (),
        _ if { x = 2; false } => (),
        _ => (),
    }
}
