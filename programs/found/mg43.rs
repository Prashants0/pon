// Once: rustc prints true true, Pon false false (all modes, ARM64 and Rosetta).
// The address of a field of type () is not inside its struct but always the same one.
#[repr(C)]
struct B { a: u32, x: (), c: u32 }
fn main() {
    let b = B { a: 1, x: (), c: 2 };
    println!("{} {}", &raw const b.x as usize == &raw const b as usize + 4, std::ptr::addr_eq(&b.x, &b.c));
}
