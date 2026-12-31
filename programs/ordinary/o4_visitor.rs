// A tree of shapes in a drawing, walked by visitors with an associated result type: areas, bounds, an SVG-like text.
use std::fmt::Write as _;

#[derive(Debug, Clone, PartialEq)]
enum Shape {
    Circle { cx: f64, cy: f64, r: f64 },
    Rect { x: f64, y: f64, w: f64, h: f64 },
    Line { from: (f64, f64), to: (f64, f64) },
    Group { name: String, dx: f64, dy: f64, children: Vec<Shape> },
}

trait Visitor {
    type Output;
    fn circle(&mut self, cx: f64, cy: f64, r: f64) -> Self::Output;
    fn rect(&mut self, x: f64, y: f64, w: f64, h: f64) -> Self::Output;
    fn line(&mut self, from: (f64, f64), to: (f64, f64)) -> Self::Output;
    fn group(&mut self, name: &str, offset: (f64, f64), children: Vec<Self::Output>) -> Self::Output;
    /// Called before the children of a group and after them.
    fn enter(&mut self, _name: &str, _offset: (f64, f64)) {}
    fn leave(&mut self) {}
}

impl Shape {
    fn accept<V: Visitor>(&self, visitor: &mut V) -> V::Output {
        match self {
            Shape::Circle { cx, cy, r } => visitor.circle(*cx, *cy, *r),
            Shape::Rect { x, y, w, h } => visitor.rect(*x, *y, *w, *h),
            Shape::Line { from, to } => visitor.line(*from, *to),
            Shape::Group { name, dx, dy, children } => {
                visitor.enter(name, (*dx, *dy));
                let results = children.iter().map(|c| c.accept(visitor)).collect();
                visitor.leave();
                visitor.group(name, (*dx, *dy), results)
            }
        }
    }
}

struct Area;

impl Visitor for Area {
    type Output = f64;
    fn circle(&mut self, _: f64, _: f64, r: f64) -> f64 {
        std::f64::consts::PI * r * r
    }
    fn rect(&mut self, _: f64, _: f64, w: f64, h: f64) -> f64 {
        w * h
    }
    fn line(&mut self, _: (f64, f64), _: (f64, f64)) -> f64 {
        0.0
    }
    fn group(&mut self, _: &str, _: (f64, f64), children: Vec<f64>) -> f64 {
        children.iter().sum()
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct Bounds {
    min: (f64, f64),
    max: (f64, f64),
}

impl Bounds {
    fn join(self, other: Bounds) -> Bounds {
        Bounds { min: (self.min.0.min(other.min.0), self.min.1.min(other.min.1)), max: (self.max.0.max(other.max.0), self.max.1.max(other.max.1)) }
    }
    fn moved(self, (dx, dy): (f64, f64)) -> Bounds {
        Bounds { min: (self.min.0 + dx, self.min.1 + dy), max: (self.max.0 + dx, self.max.1 + dy) }
    }
}

struct BoundsOf;

impl Visitor for BoundsOf {
    type Output = Option<Bounds>;
    fn circle(&mut self, cx: f64, cy: f64, r: f64) -> Option<Bounds> {
        Some(Bounds { min: (cx - r, cy - r), max: (cx + r, cy + r) })
    }
    fn rect(&mut self, x: f64, y: f64, w: f64, h: f64) -> Option<Bounds> {
        Some(Bounds { min: (x, y), max: (x + w, y + h) })
    }
    fn line(&mut self, from: (f64, f64), to: (f64, f64)) -> Option<Bounds> {
        Some(Bounds { min: (from.0.min(to.0), from.1.min(to.1)), max: (from.0.max(to.0), from.1.max(to.1)) })
    }
    fn group(&mut self, _: &str, offset: (f64, f64), children: Vec<Option<Bounds>>) -> Option<Bounds> {
        children.into_iter().flatten().reduce(Bounds::join).map(|b| b.moved(offset))
    }
}

/// Writes the drawing as text; the offsets of the groups around a shape are added to its place.
#[derive(Default)]
struct Writer {
    out: String,
    offsets: Vec<(f64, f64)>,
    counts: [usize; 4],
}

impl Writer {
    fn at(&self, (x, y): (f64, f64)) -> (f64, f64) {
        self.offsets.iter().fold((x, y), |(x, y), (dx, dy)| (x + dx, y + dy))
    }
    fn indent(&mut self) {
        for _ in 0..self.offsets.len() {
            self.out.push_str("  ");
        }
    }
}

impl Visitor for Writer {
    type Output = ();
    fn circle(&mut self, cx: f64, cy: f64, r: f64) {
        let (x, y) = self.at((cx, cy));
        self.indent();
        writeln!(self.out, "<circle cx=\"{x}\" cy=\"{y}\" r=\"{r}\"/>").unwrap();
        self.counts[0] += 1;
    }
    fn rect(&mut self, x: f64, y: f64, w: f64, h: f64) {
        let (x, y) = self.at((x, y));
        self.indent();
        writeln!(self.out, "<rect x=\"{x}\" y=\"{y}\" width=\"{w}\" height=\"{h}\"/>").unwrap();
        self.counts[1] += 1;
    }
    fn line(&mut self, from: (f64, f64), to: (f64, f64)) {
        let (a, b) = (self.at(from), self.at(to));
        self.indent();
        writeln!(self.out, "<line x1=\"{}\" y1=\"{}\" x2=\"{}\" y2=\"{}\"/>", a.0, a.1, b.0, b.1).unwrap();
        self.counts[2] += 1;
    }
    fn enter(&mut self, name: &str, offset: (f64, f64)) {
        self.indent();
        writeln!(self.out, "<g id=\"{name}\">").unwrap();
        self.offsets.push(offset);
        self.counts[3] += 1;
    }
    fn leave(&mut self) {
        self.offsets.pop();
        self.indent();
        self.out.push_str("</g>\n");
    }
    fn group(&mut self, _: &str, _: (f64, f64), _: Vec<()>) {}
}

/// Finds the names of the groups that hold something larger than a limit, with the path to them.
struct Finder<F: Fn(f64) -> bool> {
    wanted: F,
    path: Vec<String>,
}

impl<F: Fn(f64) -> bool> Visitor for Finder<F> {
    type Output = Vec<String>;
    fn circle(&mut self, _: f64, _: f64, r: f64) -> Vec<String> {
        if (self.wanted)(2.0 * r) { vec![format!("{}/circle", self.path.join("/"))] } else { vec![] }
    }
    fn rect(&mut self, _: f64, _: f64, w: f64, h: f64) -> Vec<String> {
        if (self.wanted)(w.max(h)) { vec![format!("{}/rect", self.path.join("/"))] } else { vec![] }
    }
    fn line(&mut self, from: (f64, f64), to: (f64, f64)) -> Vec<String> {
        if (self.wanted)((to.0 - from.0).hypot(to.1 - from.1)) { vec![format!("{}/line", self.path.join("/"))] } else { vec![] }
    }
    fn enter(&mut self, name: &str, _: (f64, f64)) {
        self.path.push(name.to_string());
    }
    fn leave(&mut self) {
        self.path.pop();
    }
    fn group(&mut self, _: &str, _: (f64, f64), children: Vec<Vec<String>>) -> Vec<String> {
        children.concat()
    }
}

fn group(name: &str, dx: f64, dy: f64, children: Vec<Shape>) -> Shape {
    Shape::Group { name: name.to_string(), dx, dy, children }
}

fn main() {
    let wheel = |x: f64| group("wheel", x, 30.0, vec![Shape::Circle { cx: 0.0, cy: 0.0, r: 8.0 }, Shape::Circle { cx: 0.0, cy: 0.0, r: 2.5 }]);
    let car = group("car", 100.0, 50.0, vec![
        Shape::Rect { x: 0.0, y: 10.0, w: 80.0, h: 20.0 },
        group("cabin", 20.0, 0.0, vec![Shape::Rect { x: 0.0, y: 0.0, w: 35.0, h: 10.0 }, Shape::Line { from: (17.5, 0.0), to: (17.5, 10.0) }]),
        wheel(15.0),
        wheel(65.0),
    ]);
    let scene = group("scene", 0.0, 0.0, vec![Shape::Line { from: (0.0, 88.0), to: (300.0, 88.0) }, car.clone(), group("empty", 5.0, 5.0, vec![]), Shape::Circle { cx: 250.0, cy: 20.0, r: 12.0 }]);

    println!("area of the car: {:.3}", car.accept(&mut Area));
    println!("area of the scene: {:.3}", scene.accept(&mut Area));
    println!("bounds of the car: {:?}", car.accept(&mut BoundsOf));
    println!("bounds of the scene: {:?}", scene.accept(&mut BoundsOf));
    println!("bounds of nothing: {:?}", group("none", 1.0, 1.0, vec![]).accept(&mut BoundsOf));
    let mut writer = Writer::default();
    scene.accept(&mut writer);
    print!("{}", writer.out);
    println!("circles, rects, lines, groups: {:?}", writer.counts);
    for limit in [10.0, 30.0, 100.0, 1000.0] {
        let mut finder = Finder { wanted: |size| size > limit, path: Vec::new() };
        println!("larger than {limit}: {:?}", scene.accept(&mut finder));
    }
    let mut small = Finder { wanted: |size| size <= 10.0, path: vec!["root".to_string()] };
    println!("at most 10: {:?}", scene.accept(&mut small));
}
