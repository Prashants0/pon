// Both debug and release: rustc accepts contravariance inside PhantomData, Tovi rejects wrong-lifetime.
use std::marker::PhantomData;
struct W<'a>(PhantomData<fn(&'a str)>);
fn f<'a:'b,'b>(x:W<'b>)->W<'a>{x}
fn main(){}
