// Both debug and release: rustc prints "hi", Tovi rejects error[use-after-move] (`let _: String = s;` should not move `s`); tovi55 does it too.
fn main() {
    let s = String::from("hi");
    let _: String = s;
    println!("{}", s);
}
