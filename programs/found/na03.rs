// Memory leak, valid Rust (no rustc error), drops seed 52000: empty Box<[T]> into_vec loses the allocation. Interpreter reports one allocation left.
fn main() { let mut v = vec![1,2]; v.clear(); let x = v.into_boxed_slice().into_vec(); drop(x); }
