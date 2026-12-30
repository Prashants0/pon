fn main() {
    let a = vec![1, 2];
    let mut s = &a[..];
    println!("{:?}", <[i32]>::split_off_first(&mut s));
}
