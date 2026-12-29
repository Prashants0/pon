//! Different shapes behind one trait, sorted and grouped into a report.

use std::collections::BTreeMap;
use std::f64::consts::PI;

trait Shape {
    fn name(&self) -> &'static str;
    fn area(&self) -> f64;
    fn perimeter(&self) -> f64;

    /// 1.0 for a circle, smaller for everything else.
    fn roundness(&self) -> f64 {
        4.0 * PI * self.area() / self.perimeter().powi(2)
    }
}

struct Circle {
    radius: f64,
}

struct Rectangle {
    width: f64,
    height: f64,
}

struct Triangle {
    sides: [f64; 3],
}

struct Polygon {
    points: Vec<(f64, f64)>,
}

impl Shape for Circle {
    fn name(&self) -> &'static str {
        "circle"
    }

    fn area(&self) -> f64 {
        PI * self.radius * self.radius
    }

    fn perimeter(&self) -> f64 {
        2.0 * PI * self.radius
    }
}

impl Shape for Rectangle {
    fn name(&self) -> &'static str {
        if self.width == self.height { "square" } else { "rectangle" }
    }

    fn area(&self) -> f64 {
        self.width * self.height
    }

    fn perimeter(&self) -> f64 {
        2.0 * (self.width + self.height)
    }
}

impl Triangle {
    /// Returns `None` when the three sides cannot meet.
    fn new(a: f64, b: f64, c: f64) -> Option<Self> {
        let possible = a + b > c && a + c > b && b + c > a;
        possible.then_some(Triangle { sides: [a, b, c] })
    }
}

impl Shape for Triangle {
    fn name(&self) -> &'static str {
        "triangle"
    }

    fn area(&self) -> f64 {
        let half = self.perimeter() / 2.0;
        self.sides.iter().fold(half, |product, side| product * (half - side)).sqrt()
    }

    fn perimeter(&self) -> f64 {
        self.sides.iter().sum()
    }
}

impl Polygon {
    fn edges(&self) -> impl Iterator<Item = ((f64, f64), (f64, f64))> + '_ {
        self.points.iter().copied().zip(self.points.iter().copied().cycle().skip(1))
    }
}

impl Shape for Polygon {
    fn name(&self) -> &'static str {
        "polygon"
    }

    fn area(&self) -> f64 {
        self.edges().map(|((x1, y1), (x2, y2))| x1 * y2 - x2 * y1).sum::<f64>().abs() / 2.0
    }

    fn perimeter(&self) -> f64 {
        self.edges().map(|((x1, y1), (x2, y2))| (x2 - x1).hypot(y2 - y1)).sum()
    }
}

fn main() {
    let mut shapes: Vec<Box<dyn Shape>> = vec![
        Box::new(Circle { radius: 1.5 }),
        Box::new(Rectangle { width: 4.0, height: 2.5 }),
        Box::new(Rectangle { width: 3.0, height: 3.0 }),
        Box::new(Polygon { points: vec![(0.0, 0.0), (4.0, 0.0), (4.0, 1.0), (1.0, 1.0), (1.0, 3.0), (0.0, 3.0)] }),
        Box::new(Circle { radius: 0.75 }),
        Box::new(Polygon { points: vec![(2.0, 0.0), (4.0, 1.5), (3.0, 4.0), (1.0, 4.0), (0.0, 1.5)] }),
        Box::new(Rectangle { width: 12.0, height: 0.5 }),
    ];
    let mut impossible = 0;
    for (a, b, c) in [(3.0, 4.0, 5.0), (1.0, 2.0, 8.0), (2.0, 2.0, 2.0)] {
        match Triangle::new(a, b, c) {
            Some(triangle) => shapes.push(Box::new(triangle)),
            None => impossible += 1,
        }
    }

    shapes.sort_by(|a, b| b.area().total_cmp(&a.area()));
    println!("{:<10} {:>8} {:>10} {:>10}", "shape", "area", "perimeter", "roundness");
    for shape in &shapes {
        println!("{:<10} {:>8.2} {:>10.2} {:>10.3}", shape.name(), shape.area(), shape.perimeter(), shape.roundness());
    }

    let mut groups: BTreeMap<&str, Vec<&dyn Shape>> = BTreeMap::new();
    for shape in &shapes {
        groups.entry(shape.name()).or_default().push(shape.as_ref());
    }
    println!("\nBy kind:");
    for (name, members) in &groups {
        let total: f64 = members.iter().map(|shape| shape.area()).sum();
        println!("{name:<10} {} x, total area {total:>6.2}, mean {:>6.2}", members.len(), total / members.len() as f64);
    }

    let roundest = shapes.iter().max_by(|a, b| a.roundness().total_cmp(&b.roundness()));
    let longest = shapes.iter().max_by(|a, b| a.perimeter().total_cmp(&b.perimeter()));
    if let (Some(roundest), Some(longest)) = (roundest, longest) {
        println!("\nRoundest: {}, longest outline: {} ({:.2})", roundest.name(), longest.name(), longest.perimeter());
    }
    println!("Impossible triangles left out: {impossible}");
}
