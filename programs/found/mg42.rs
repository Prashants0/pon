// Once: rustc prints 8 8 false, Pon 1 1 true.
// In a #[repr(C)] struct a field without a size, as [u64; 0], also moves the next one to its alignment. size_of of such a struct
// is refused, but where its fields are is not. Without repr(C) the size is right.
#[repr(C)]
struct B { a: u8, z: [u64; 0], y: u8 }
#[repr(C)]
struct Z { q: [u64; 0] }
#[repr(C)]
struct C { a: u8, z: Z, y: u8 }
#[repr(C)]
struct E { a: u8, x: [u8; 0], z: [u64; 0], y: [u8; 0] }
fn main() {
    let b = B { a: 1, z: [], y: 2 };
    let c = C { a: 1, z: Z { q: [] }, y: 2 };
    let e = E { a: 1, x: [], z: [], y: [] };
    println!("{} {} {}", &raw const b.y as usize - &raw const b as usize, &raw const c.y as usize - &raw const c as usize, std::ptr::eq(&e.x, &e.y));
}
