fn main() {
    let mut total = 0usize;
    let from: Vec<u32> = (0..64).collect();
    for r in 0..2_000_000usize {
        let n = r % 7;
        let to: Vec<u32> = from[n..n * 2].iter().map(|x| x + 1).collect();
        total += to.iter().map(|&x| x as usize).sum::<usize>() + to.len();
    }
    println!("{total}");
}
