// Both debug and release: rustc accepts contravariance of the function argument, Tovi rejects wrong-lifetime.
struct W<'a>(fn(&'a str));
fn f<'a: 'b,'b>(x:W<'b>)->W<'a>{x}
fn main() {}
