// A constant or `static` that holds a function was not called by its path:
// `S::AREA(2.0)` was `not-a-function`.
struct S;

impl S {
    const AREA: fn(f64) -> f64 = |r| r * 2.0;
}

trait Step {
    const NEXT: fn(i32) -> i32;
}

struct Up;
struct Abs;

impl Step for Up {
    const NEXT: fn(i32) -> i32 = |a| a + 1;
}

impl Step for Abs {
    const NEXT: fn(i32) -> i32 = i32::abs;
}

fn walk<T: Step>(x: i32) -> i32 {
    T::NEXT(x) + <T as Step>::NEXT(x + 1)
}

mod names {
    pub const EMPTY: fn() -> String = String::new;
    pub static LESS: fn(i32, i32) -> i32 = |a, b| a - b;
}

static LEN: fn(&str) -> usize = str::len;
const OPS: [fn(i32) -> i32; 2] = [|x| x + 1, |x| x * 2];

fn main() {
    println!("{} {}", S::AREA(2.0), LEN("abc"));
    println!("{} {} {}", walk::<Up>(-5), walk::<Abs>(-5), <Up as Step>::NEXT(3));
    println!("{:?} {} {}", names::EMPTY(), names::LESS(5, 3), OPS[1](4));
    [1, 2].into_iter().map(S::double).for_each(|x| println!("{x}"));
}

impl S {
    fn double(x: i32) -> i32 { x * 2 }
}
