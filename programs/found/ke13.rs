// Both debug and release: rustc accepts covariance of the function result, Tovi rejects wrong-lifetime.
struct W<'a>(fn()->&'a str);
fn f<'a: 'b,'b>(x:W<'a>)->W<'b>{x}
fn main() {}
