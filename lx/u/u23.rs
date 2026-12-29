use std::convert::Infallible;
struct H<E> { r: Result<Vec<i32>, E> } impl H<Infallible> { fn get(self) -> Vec<i32> { let Ok(v) = self.r; v } fn see(&self) -> usize { let Ok(v) = &self.r; v.len() } } fn main() { let h = H { r: Ok(vec![1, 2]) }; println!("{:?}", h.get()); }
