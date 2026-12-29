struct Fib {
    a: u64,
    b: u64,
}

impl Fib {
    fn new() -> Self {
        Self { a: 0, b: 1 }
    }
}

impl Iterator for Fib {
    type Item = u64;
    fn next(&mut self) -> Option<u64> {
        let out = self.a;
        let next = self.a.checked_add(self.b)?;
        self.a = self.b;
        self.b = next;
        Some(out)
    }
}

struct RunLengths<I: Iterator> {
    iter: std::iter::Peekable<I>,
}

impl<I: Iterator> RunLengths<I> {
    fn new(iter: I) -> Self {
        Self { iter: iter.peekable() }
    }
}

impl<I> Iterator for RunLengths<I>
where
    I: Iterator,
    I::Item: PartialEq,
{
    type Item = (I::Item, usize);

    fn next(&mut self) -> Option<Self::Item> {
        let first = self.iter.next()?;
        let mut count = 1usize;
        while self.iter.peek() == Some(&first) {
            self.iter.next();
            count += 1;
        }
        Some((first, count))
    }
}

struct MergeSorted<A, B>
where
    A: Iterator,
    B: Iterator<Item = A::Item>,
{
    a: std::iter::Peekable<A>,
    b: std::iter::Peekable<B>,
}

impl<A, B> MergeSorted<A, B>
where
    A: Iterator,
    B: Iterator<Item = A::Item>,
{
    fn new(a: A, b: B) -> Self {
        Self { a: a.peekable(), b: b.peekable() }
    }
}

impl<A, B> Iterator for MergeSorted<A, B>
where
    A: Iterator,
    B: Iterator<Item = A::Item>,
    A::Item: Ord,
{
    type Item = A::Item;

    fn next(&mut self) -> Option<Self::Item> {
        match (self.a.peek(), self.b.peek()) {
            (Some(va), Some(vb)) => {
                if va <= vb { self.a.next() } else { self.b.next() }
            }
            (Some(_), None) => self.a.next(),
            (None, Some(_)) => self.b.next(),
            (None, None) => None,
        }
    }
}

fn main() {
    let fibs: Vec<u64> = Fib::new().take(12).collect();
    println!("fib12 = {fibs:?}");

    let even_fib_sum: u64 = Fib::new().take_while(|&x| x < 10_000).filter(|x| x % 2 == 0).sum();
    println!("even fib < 10000 sum = {even_fib_sum}");

    let rle: Vec<(char, usize)> = RunLengths::new("aaabbcdddda".chars()).collect();
    println!("rle = {rle:?}");

    let merged: Vec<i32> = MergeSorted::new([1, 4, 7, 10].into_iter(), [2, 3, 7, 9, 12].into_iter()).collect();
    println!("merged = {merged:?}");
}
