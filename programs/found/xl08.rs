// Fault (Medium, needless refusal of ordinary programs): a match with a guard, since boxes3 is in the joined line (80f274413).
// Place: the borrows that hold what a match looks at while a guard runs (8d0faddd7, d4e5d2109, e4d932c41, c86ca0fa7).
// Cure: only the place that is matched and what its patterns look at, not the whole value around it (`self`, `y`), and
//   `ref mut` bindings of the arms may not count as in use before their arm is chosen.
// How to see it: tovi check xl08.rs (or run); found by tovi_fuzz seeds 19000828, 19400265, 19500301, 19500930, 19500960 (--release).
// expected (rustc): compiles, prints "0 1 7"
// got (Tovi): error[borrow-conflict]: `x1` cannot be used here, because `(&mut y.f)` is borrowed .. and used again ..
//   and the same kind of message for each of the functions below
struct Y { f: f64, b: Result<f64, i32> }
fn other_field(w: u32, y: &mut Y) -> u32 {
    let r: &mut f64 = &mut y.f;
    match y.b {
        Ok(_x) if true => { if *r >= 0.0 { return w; } }
        _ => {}
    }
    0
}
struct Item { n: String, sum: Option<Vec<i64>>, next: &'static str }
impl Item {
    fn field_taken_apart(&mut self) -> usize {
        let Item { n: ref mut o, next: s, .. } = *self;
        match self.sum {
            Some(ref _u) if true => {}
            _ => o.push_str(s),
        }
        self.n.len()
    }
}
struct Node {}
struct Two { y: Vec<usize>, i: Node, a: usize }
impl Two {
    fn guard_after_wildcard(&mut self) -> &mut usize {
        let b: &mut Vec<usize> = &mut self.y;
        match self.i {
            _ => b.push(1),
            ref mut _e if true => b.push(2),
        }
        &mut self.a
    }
}
enum Shape { V { w: Vec<Shape> }, B(Vec<Shape>), On }
fn in_a_loop(c: bool, s: &mut Shape) -> &Shape {
    for _ in "a b".split_whitespace() {
        match *s {
            Shape::V { w: ref mut acc } | Shape::B(ref mut acc) if c => { acc.clear(); }
            _ => {}
        }
    }
    &Shape::On
}
fn main() {
    let mut y = Y { f: -1.0, b: Err(1) };
    let mut i = Item { n: String::new(), sum: None, next: "a" };
    let mut t = Two { y: vec![], i: Node {}, a: 7 };
    in_a_loop(true, &mut Shape::B(vec![Shape::V { w: vec![] }]));
    println!("{} {} {}", other_field(3, &mut y), i.field_taken_apart(), t.guard_after_wildcard());
}
