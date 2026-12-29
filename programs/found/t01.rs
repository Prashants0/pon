fn main() {
    let a = "abcdef".len();
    if a == 5 { unreachable!() }
    println!("{}", a);
    if a == 5 { todo!() }
    println!("{a}");
}
