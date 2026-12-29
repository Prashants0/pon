struct D(i32); impl Drop for D { fn drop(&mut self) { print!("{} ", self.0); } } fn d(n: i32) -> D { D(n) } fn eat<T>(_: T) {} fn a3(n: i32) -> [D; 3] { [D(n), D(n + 1), D(n + 2)] }
fn f(n: u32) { let a = a3(n as i32 * 10); if n == 0 { let [_, _x, _] = a; return; } f(n - 1); let [y, ..] = a; print!("y{} ", y.0); } fn main() { f(2); println!(); }
