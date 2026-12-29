// Kind: wrong accept
// Severity: high (accepts invalid #[repr(transparent)] structs and enums with 2 non-ZST fields)
// rustc --edition 2024: refuses with E0690 (`transparent struct needs at most one non-trivial field,
// but has 2` and `the variant of a transparent enum needs at most one non-trivial field, but has 2`).
// pon55: accepts and runs it. Also accepts `type PhantomData<T> = T;` and `mod m { pub struct PhantomData<T>(pub T); }`.
// Source: crates/pon_front/src/item.rs (`one_field` only checks `modules::short(&of.name) == "PhantomData"`
// without verifying it refers to `std::marker::PhantomData`).
struct PhantomData<T>(T);

#[repr(transparent)]
struct S(i32, PhantomData<i32>);

#[repr(transparent)]
enum E {
    A(i32, PhantomData<i32>),
}

fn main() {
    let s = S(1, PhantomData(2));
    let E::A(x, y) = E::A(3, PhantomData(4));
    println!("{} {} {} {}", s.0, s.1.0, x, y.0);
}
