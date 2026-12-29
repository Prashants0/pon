// zb05: #[repr(transparent)] must check the resolved std::marker::PhantomData type, not the name (E0690).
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
