// A guard cannot replace the reference whose target is tested.
fn main() {
    let a = 1;
    let b = 2;
    let mut x = &a;
    match x {
        &0 if { x = &b; false } => (),
        _ => (),
    }
}
