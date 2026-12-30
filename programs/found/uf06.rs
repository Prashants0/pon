// What a loop keeps in registers is in memory when the loop panics.
struct Log { done: u32, sum: i64 }
impl Drop for Log { fn drop(&mut self) { println!("done {} sum {}", self.done, self.sum); } }
#[inline(never)] fn work(log: &mut Log, a: &[i64], at: &[usize]) { for &i in at { log.sum += a[i]; log.done += 1; } }
fn main() { let mut log = Log { done: 0, sum: 0 }; work(&mut log, &[5, 6, 7], &[0, 1, 2, 3]); }
