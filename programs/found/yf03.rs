// A reference to a division whose left side is a reference: the compiler crashed (types.rs, `machine`).
struct V(i32);
impl std::ops::Div<i32> for V { type Output = i32; fn div(self, d: i32) -> i32 { self.0 / d } }
fn show(x: &i32) -> i32 { println!("{x}"); *x }
fn half<T: std::ops::Div<Output = T> + Copy>(a: T, b: T) -> T { let r = &(a / b); *r }
fn main() {
    let list = vec![9, 20, 31];
    let sum: i32 = list.iter().map(|x| show(&(x / 2)) + show(&(x % &4))).sum();
    println!("{sum}");
    list.iter().for_each(|x| { show(&(*x / 3)); });
    println!("{} {}", show(&(V(8) / 2)), half(7.0, 2.0));
    println!("{} {}", half(7, 2), show(&(7 / 2)));
}
