// rustc --edition=2024 accepts and prints 3. Tovi rejects with misplaced-let.
fn main(){if let Some(x)=Some(3) && (|| x>0)() {println!("{x}");}}
