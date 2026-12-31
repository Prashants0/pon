// Behavior, both modes, Iterator::enumerate().nth_back(1). rustc bbhSome((0, 0)), Tovi bhbhSome((0, 0)).
struct A(i32, i32);
impl Iterator for A {
    type Item = i32;
    fn next(&mut self) -> Option<i32> { if self.1 == self.0 { return None } self.1 += 1; Some(self.1-1) }
    fn size_hint(&self) -> (usize, Option<usize>) { print!("h"); ((self.0-self.1) as usize, Some((self.0-self.1) as usize)) }
}
impl ExactSizeIterator for A {}
impl DoubleEndedIterator for A {
    fn next_back(&mut self) -> Option<i32> { if self.0==self.1 { return None } self.0-=1; print!("b"); Some(self.0) }
}
fn main(){println!("{:?}",A(2,0).enumerate().nth_back(1));}
