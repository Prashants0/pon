#[derive(Debug)]
struct Histogram<const N: usize> { buckets: [u32; N] }
impl<const N: usize> Default for Histogram<N> {
    fn default() -> Self { Histogram { buckets: [0; N] } }
}
#[derive(Debug, Default)]
struct Counters { sent: u32, latency: Histogram<3> }
fn main() { println!("{:?}", Counters::default()); }
