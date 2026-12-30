// ve06: a destructor panics while a panic is running already: before the program aborts, rustc still drops the elements (fields) after it.
// rustc: d1 d2 d3 (debug and -O). Pon 9d42cdb9 --release: d1 only; its debug is right, and 2886f5ee was right in both. Same with a tuple and a struct;
// programs/found/uf02 (a Vec) fails in tools/programs.py for the same reason. If only one panic runs, nothing is lost.
// `for x in vec` that panics with the rest still in the iterator loses d3 in 2886f5ee too, in both modes.
struct D(i32); impl Drop for D { fn drop(&mut self) { println!("d{}", self.0); if self.0 == 1 { panic!("in drop") } } }
fn main() { let _v = [D(1), D(2), D(3)]; let n = std::env::args().count(); println!("{}", [1, 2][n + 1]); }
