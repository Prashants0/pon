trait A { fn split_off_first(self) -> i32; }
impl A for &[i32] { fn split_off_first(self) -> i32 { 77 } }
fn main() {
    let a = [1, 2];
    let mut s = &a[..];
    println!("{:?}", s.split_off_first());
}
