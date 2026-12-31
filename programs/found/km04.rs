// LOW (needless refusal, new: 8252fdf0 accepts): rustc prints "m" and 3. The value is a literal `None` or `Some`, so it is certain that neither division runs. crates/tovi_front/src/certain.rs, Walk::fits and K::Is
fn main() {
    let o: Option<i32> = None;
    if let Some(_) = o { println!("{}", 1 / 0); }
    println!("m");
    let Some(x) = Some(3) else { println!("{}", 1 / 0); return };
    println!("{x}");
}
