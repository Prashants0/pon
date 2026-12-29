// Both debug and release: rustc prints "hi", Pon rejects error[use-after-move] (`let _: String = s;` should not move `s`); pon55 does it too.
fn main() {
    let s = String::from("hi");
    let _: String = s;
    println!("{}", s);
}
