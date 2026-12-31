// rustc (edition 2024, debug & -O): prints 0
// tovi65 (debug & --release): prints 1 (calls .map closure even though 0..0 is empty; Zip::next kind_of bit 2 missing for IntoIter/ArrayIter/Range<char>/Rev/Take/RepeatN/Once/RangeInclusive)
fn main() {
    let mut c = 0;
    let _: Vec<_> = vec![1, 2, 3].into_iter().map(|x| { c += 1; x }).zip(0..0).collect();
    println!("{}", c);
}
