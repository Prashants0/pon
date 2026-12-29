// When an inner iterator of `flat_map` and `flatten` goes away: `next` lets go of it before it makes the next one,
// `try_fold` and all that Rust makes of it do so afterwards, also from within other iterators.
struct It(&'static str, i32, i32);
impl Iterator for It {
    type Item = i32;
    fn next(&mut self) -> Option<i32> { print!("{}n", self.0); if self.1 >= self.2 { None } else { self.1 += 1; Some(self.1) } }
    fn size_hint(&self) -> (usize, Option<usize>) { let n = (self.2 - self.1) as usize; print!("{}h", self.0); (n, Some(n)) }
}
impl Drop for It { fn drop(&mut self) { print!("~{} ", self.0); } }
struct Pack(i32);
impl IntoIterator for Pack { type Item = i32; type IntoIter = It; fn into_iter(self) -> It { print!("in "); It("p", 0, self.0 % 3) } }

fn flat() -> impl Iterator<Item = i32> { It("o", 0, 4).flat_map(|x| { print!("<{x}>"); It("i", 0, x % 3) }) }
fn packed() -> impl Iterator<Item = i32> { It("o", 0, 4).map(|x| Pack(x)).flatten() }
fn twice() -> impl Iterator<Item = i32> { It("o", 0, 3).flat_map(|x| It("m", 0, x).flat_map(|y| It("i", 0, y))) }

fn then<I: Iterator<Item = i32>>(mut it: I, name: &str) { println!(" then {:?} {name}", it.next()); }
fn all<I: Iterator<Item = i32>>(name: &str, make: impl Fn() -> I) {
    for k in [1, 2, 7] {
        let mut it = make(); print!("{:?}", it.try_fold(0, |s, x| if x == k { None } else { Some(s + x) })); then(it, name);
        let mut it = make(); print!("{:?}", it.try_for_each(|x| if x == k { Err(x) } else { Ok(()) })); then(it, name);
        let mut it = make(); print!("{} ", it.any(|x| x == k)); then(it, name);
        let mut it = make(); print!("{} ", it.all(|x| x != k)); then(it, name);
        let mut it = make(); print!("{:?}", it.find(|x| *x == k)); then(it, name);
        let mut it = make(); print!("{:?}", it.find_map(|x| if x == k { Some(x) } else { None })); then(it, name);
        let mut it = make(); print!("{:?}", it.position(|x| x == k)); then(it, name);
        let mut it = make(); print!("{:?}", it.nth(k as usize / 2)); then(it, name);
    }
    let v: Vec<i32> = make().collect(); println!("{v:?}");
    for x in make() { print!("[{x}]") }
    println!("{} {:?}", make().eq(vec![1, 1, 2, 1]), make().cmp(vec![1, 1, 2, 1]));
    println!("{:?} {}", make().partial_cmp(vec![1, 2]), make().lt(vec![1, 1, 2, 5]));
    println!("{} {}", make().is_sorted(), make().is_sorted_by_key(|x| -x));
    let v: Result<Vec<i32>, i32> = make().map(|x| if x == 9 { Err(x) } else { Ok(x) }).collect(); println!("{v:?}");
    let v: Option<i32> = make().map(|x| if x == 9 { None } else { Some(x) }).sum(); println!("{v:?}");
    println!("{:?} {} {:?}", make().max(), make().count(), make().last());
    let (a, b): (Vec<i32>, Vec<i32>) = make().partition(|x| *x > 1); println!("{a:?} {b:?}");
    let mut it = make(); let n: i32 = it.by_ref().take(2).sum(); print!("{n}"); then(it, name);
    let mut it = make(); print!("{:?}", it.by_ref().find(|x| *x == 2)); then(it, name);
}
fn wrapped<I: Iterator<Item = i32>>(make: impl Fn() -> I + Copy) {
    all("", make);
    all("map", || make().map(|x| x * 1));
    all("filter", || make().filter(|x| *x != 2));
    all("filter_map", || make().filter_map(|x| if x == 1 { None } else { Some(x) }));
    all("inspect", || make().inspect(|x| print!("({x})")));
    all("enumerate", || make().enumerate().map(|(_, x)| x));
    all("chain", || make().chain(It("z", 0, 2)));
    all("chained", || It("z", 0, 2).chain(make()));
    all("take", || make().take(4));
    all("take 0", || make().take(0));
    all("skip", || make().skip(2));
    all("step_by", || make().step_by(2));
    all("take_while", || make().take_while(|x| *x < 3));
    all("skip_while", || make().skip_while(|x| *x < 2));
    all("map_while", || make().map_while(|x| if x < 3 { Some(x) } else { None }));
    all("scan", || make().scan(0, |a, x| { *a += x; if *a < 6 { Some(x) } else { None } }));
    all("peekable", || { let mut p = make().peekable(); print!("{:?}", p.peek()); p });
    all("fuse", || make().fuse());
    all("zip", || make().zip(It("z", 0, 9)).map(|(x, _)| x));
}
fn main() {
    wrapped(flat);
    all("packed", packed);
    all("packed, filter", || packed().filter(|x| *x != 2));
    all("twice", twice);
    all("twice, take", || twice().take(2));
    // Of a `dyn`, nobody knows what is in it.
    let mut b: Box<dyn Iterator<Item = i32>> = Box::new(flat());
    println!("{:?} {:?}", b.find(|x| *x == 2), b.next());
    let mut d: &mut dyn Iterator<Item = i32> = &mut flat();
    println!("{:?} {:?} {}", (&mut d).any(|x| x == 1), (&mut d).try_fold(0, |a, x| Some(a + x)), (&mut d).take(2).count());
}
